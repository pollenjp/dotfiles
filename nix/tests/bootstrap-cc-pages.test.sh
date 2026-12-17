#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-cc-pages.sh --status が出すビューアの URL と、手元の clone の取得を、使い捨ての HOME で確かめる。
#
#   bash nix/tests/bootstrap-cc-pages.test.sh [<script のパス>]
#
# flake の checks (bootstrap-cc-pages-test) が Nix のサンドボックスで流す。
# 使うのは bash・coreutils・sed・git だけ。GitHub には出ない (取得は手元の bare repo から)。ビルドはしない
# (go を PATH に入れず、ビルドの手前の「go が見つかりません」で止まる形で流す。ビルドの起こし方だけは偽の go で見る)。
#
# ## 確かめること
#
# URL は daemon と同じく ~/.config/cc-pages/config.toml の addr から組む。host は cc-pages の
# BaseURL と同じく 127.0.0.1 を localhost にし、ほかの host はそのまま出す。
#
#   - config.toml が無ければ cc-pages の既定の http://localhost:7777
#   - addr が 127.0.0.1:<port> なら http://localhost:<port>
#   - addr の host が 127.0.0.1 でなければ、その host のまま
#   - config.toml に addr が無ければ既定の http://localhost:7777
#
# 取得 (public OSS のため資格情報なしの HTTPS で取得):
#
#   - 既定の clone URL は https://github.com/pollenjp/cc-pages.git (--dry-run で確認)
#   - CC_PAGES_URL を渡すと、gh・git-gh・SSH 鍵なしで bare repo から clone できる
#   - 既存 clone の fetch は、origin が SSH URL でも HTTPS に読み替える (-c url.https://github.com/.insteadOf=...) よう git を呼び、fast-forward する
#   - 履歴が分岐していたら fast-forward できない警告だけを出し、手元の commit は残す
#
# ビルド: go は clone の中で、clone を MISE_TRUSTED_CONFIG_PATHS の頭に足して起こす (前の値は後ろに残す)。
# go が mise の shim でも、[settings] を持つ clone の mise.toml を「not trusted」で止めないため。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-cc-pages.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-cc-pages-test.XXXXXX")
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

# $1: HOME、$2: config.toml の中身 (空なら置かない)。--status の出力を <HOME>/out に書く
status_with() {
  local h=$1 toml=$2
  mkdir -p "${h}"
  if [[ -n ${toml} ]]; then
    mkdir -p "${h}/.config/cc-pages"
    printf '%s\n' "${toml}" >"${h}/.config/cc-pages/config.toml"
  fi
  # クローン先も HOME の中に向ける (ghq がある環境で流しても、手元のクローンを見に行かない)
  env HOME="${h}" CC_PAGES_DIR="${h}/clone" "${BASH}" "${script}" --status >"${h}/out" 2>&1
  echo $? >"${h}/rc"
}

# $1: 項目の名前、$2: HOME、$3: 出てほしい URL
expect_viewer() {
  local got
  got=$(sed -n 's/^ビューア: //p' "$2/out")
  if [[ $(cat "$2/rc") == 0 && ${got} == "$3" ]]; then
    ok "$1"
  else
    ng "$1" "rc=$(cat "$2/rc") ビューア=${got:-(無し)}"$'\n'"$(cat "$2/out")"
  fi
}

echo "== bootstrap-cc-pages.sh --status: ${script}"

h="${work}/t1"
status_with "${h}" ""
expect_viewer "config.toml が無ければ既定の http://localhost:7777" "${h}" "http://localhost:7777"

h="${work}/t2"
status_with "${h}" 'addr = "127.0.0.1:7778"'
expect_viewer "addr が 127.0.0.1:<port> なら http://localhost:<port>" "${h}" "http://localhost:7778"

h="${work}/t3"
status_with "${h}" 'addr = "192.168.1.5:7000"'
expect_viewer "addr の host が 127.0.0.1 でなければ、その host のまま" "${h}" "http://192.168.1.5:7000"

h="${work}/t4"
status_with "${h}" 'root = "/srv/cc-pages"'
expect_viewer "config.toml に addr が無ければ既定の http://localhost:7777" "${h}" "http://localhost:7777"

export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.com GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.com
# 流す人の env の git の設定 (Claude のセッションの GIT_CONFIG_* など) も効かせない
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null GIT_CONFIG_COUNT=0

# 要るコマンドだけを並べた PATH (go は入れない)
sys_bin="${work}/sys-bin"
mkdir -p "${sys_bin}"
for c in git mkdir dirname cat rm ln env sed; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
done

# 偽の git ラッパー (引数を GIT_LOG に記録してから本物の git に渡す)。gh や git-gh は PATH に置かない
real_git=$(command -v git)
fakebin="${work}/fake-bin"
mkdir -p "${fakebin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<EOF
if [[ -n \${GIT_LOG-} ]]; then
  printf '%s\n' "\$*" >>"\${GIT_LOG}"
fi
exec "${real_git}" "\$@"
EOF
} >"${fakebin}/git"
chmod +x "${fakebin}/git"

# 手元の「GitHub」: bare repo と、そこへ commit を足すための作業用の clone。script には別の clone (cc) を渡す
bare="${work}/cc-remote.git"
git init --quiet --bare "${bare}"
git -C "${bare}" symbolic-ref HEAD refs/heads/main
git clone --quiet "${bare}" "${work}/cc-author" 2>/dev/null
printf 'package main\n' >"${work}/cc-author/main.go"
git -C "${work}/cc-author" add -A
git -C "${work}/cc-author" commit --quiet -m first
git -C "${work}/cc-author" push --quiet origin HEAD:main
# bare repo へ 1 行足した commit を送る。$1: 足す行
remote_commit() {
  printf '%s\n' "$1" >>"${work}/cc-author/main.go"
  git -C "${work}/cc-author" commit --quiet -am "$1"
  git -C "${work}/cc-author" push --quiet origin HEAD:main
}

# --dir の clone (cc) を取得するところまで流す。$1: HOME。gh・git-gh の無い PATH で流す。
run_fetch() {
  local h=$1
  mkdir -p "${h}"
  env HOME="${h}" PATH="${fakebin}:${sys_bin}" GIT_LOG="${h}/git.log" \
    "${BASH}" "${script}" --dir "${work}/cc" >"${h}/out" 2>"${h}/err"
  echo $? >"${h}/rc"
}
fetch_detail() { printf 'rc=%s\nout=%s\nerr=%s\ngit.log=%s' "$(cat "$1/rc")" "$(cat "$1/out")" "$(cat "$1/err")" "$(cat "$1/git.log" 2>/dev/null)"; }

echo "== bootstrap-cc-pages.sh の取得: ${script}"

# 5. 既定の clone URL は HTTPS (https://github.com/pollenjp/cc-pages.git)
h="${work}/t5-dry"
mkdir -p "${h}"
env HOME="${h}" PATH="${sys_bin}" "${BASH}" "${script}" --dir "${h}/new-clone" --dry-run >"${h}/out" 2>"${h}/err"
echo $? >"${h}/rc"
if [[ $(cat "${h}/rc") == 0 ]] \
  && grep -qF "git clone https://github.com/pollenjp/cc-pages.git ${h}/new-clone" "${h}/out"; then
  ok "既定の clone URL は HTTPS (https://github.com/pollenjp/cc-pages.git)"
else
  ng "既定の clone URL" "$(fetch_detail "${h}")"
fi

# 6. CC_PAGES_URL を使って、gh・git-gh・SSH 鍵なしで bare repo から clone できる
h="${work}/t6-clone"
mkdir -p "${h}"
env HOME="${h}" PATH="${fakebin}:${sys_bin}" CC_PAGES_URL="${bare}" GIT_LOG="${h}/git.log" \
  "${BASH}" "${script}" --dir "${work}/cc" >"${h}/out" 2>"${h}/err"
echo $? >"${h}/rc"
if [[ $(cat "${h}/rc") == 0 && $(git -C "${work}/cc" rev-parse HEAD) == $(git -C "${bare}" rev-parse main) ]] \
  && grep -q 'go が見つかりません' "${h}/err"; then
  ok "CC_PAGES_URL を使って資格情報なしで clone できる"
else
  ng "HTTPS clone" "$(fetch_detail "${h}")"
fi

# 7. 既存 clone の fetch は、SSH origin でも HTTPS に読み替える設定を付けて git を呼び、fast-forward する
remote_commit second
h="${work}/t7-fetch"
run_fetch "${h}"
if [[ $(cat "${h}/rc") == 0 && $(git -C "${work}/cc" rev-parse HEAD) == $(git -C "${bare}" rev-parse main) ]] \
  && grep -qF 'url.https://github.com/.insteadOf=git@github.com:' "${h}/git.log" \
  && grep -qF 'url.https://github.com/.insteadOf=ssh://git@github.com/' "${h}/git.log" \
  && grep -q 'fetch' "${h}/git.log" \
  && grep -q 'go が見つかりません' "${h}/err"; then
  ok "既存 clone の fetch は SSH origin を HTTPS に読み替える設定付きで取得して進める"
else
  ng "HTTPS fetch" "$(fetch_detail "${h}")"
fi

# 8. 履歴が分岐している: fast-forward できない警告だけを出し、手元の commit は残す
printf 'local\n' >>"${work}/cc/main.go"
git -C "${work}/cc" commit --quiet -am local
local_head=$(git -C "${work}/cc" rev-parse HEAD)
remote_commit third
h="${work}/t8-diverge"
run_fetch "${h}"
if [[ $(cat "${h}/rc") == 0 && $(git -C "${work}/cc" rev-parse HEAD) == "${local_head}" ]] \
  && grep -q 'fast-forward できませんでした' "${h}/err"; then
  ok "履歴が分岐していたら fast-forward できない警告を出し、手元の commit を残す"
else
  ng "履歴の分岐" "$(fetch_detail "${h}")"
fi

# 9. ビルド: go は clone の中で、clone を MISE_TRUSTED_CONFIG_PATHS の頭に足して (前の値は後ろに残して) 起こす。
# 偽の go は build なら cwd と MISE_TRUSTED_CONFIG_PATHS を書き留めて -o のファイルを作る
gobin="${work}/go-bin"
mkdir -p "${gobin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
if [[ ${1-} == build ]]; then
  printf 'cwd=%s\ntrusted=%s\n' "${PWD}" "${MISE_TRUSTED_CONFIG_PATHS-}" >"${GO_LOG}"
  : >"$3"
fi
exit 0
EOF
} >"${gobin}/go"
chmod +x "${gobin}/go"
h="${work}/t9-build"
mkdir -p "${h}"
env HOME="${h}" PATH="${gobin}:${sys_bin}" GO_LOG="${h}/go.log" MISE_TRUSTED_CONFIG_PATHS=/before \
  "${BASH}" "${script}" --dir "${work}/cc" --no-pull >"${h}/out" 2>"${h}/err"
echo $? >"${h}/rc"
if [[ $(cat "${h}/rc") == 0 && $(cat "${h}/go.log" 2>/dev/null) == "cwd=${work}/cc"$'\n'"trusted=${work}/cc:/before" ]] \
  && [[ -L ${h}/bin/cc-pages ]]; then
  ok "go は clone の中で、clone を MISE_TRUSTED_CONFIG_PATHS に足して起こす"
else
  ng "ビルドの trust" "$(fetch_detail "${h}")"$'\n'"go.log=$(cat "${h}/go.log" 2>/dev/null)"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
