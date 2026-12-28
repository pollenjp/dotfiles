#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/files/claude/hooks/public-vocab-guard.sh (public な repo へ出す前の public 語彙の関門) の hook と CLI (check・mark) の振る舞いを、
# 合成した hook の入力・使い捨ての git の repo・偽の gh と curl と ssh で確かめる。
#
#   bash nix/tests/public-vocab-guard.test.sh [<public-vocab-guard.sh のパス>]
#
# win-runner の CI (win/runner/tests/guard_suites.rs) は、Windows の口 (引数が無ければ dotfiles-win claude-hook public-vocab-guard、あれば
# dotfiles-win public-vocab <引数>) を呼ぶ包みを渡し、同じ例を Rust の写しにも流す (例の正本はここ 1 つ。Windows・PowerShell の tool だけの例は
# Rust の試験に書く)。
#
# flake の checks (public-vocab-guard-test) が Nix のサンドボックスで流す。使うのは bash・jq・git・coreutils と stdenv の awk だけ。gh・curl・
# ssh・ghq は、答えを env から返して呼ばれた引数を書き留める偽物で代える (ネットワークに出ない)。repo の remote の URL は github.com などに
# するが push はしない (hook は打つ前に止めるか通すかを決めるだけ)。remote-tracking ref は update-ref で作る。禁止語の一覧は架空の語の
# 見本 (下の deny.txt) で、印は使い捨ての XDG_STATE_HOME に書く。手元 (Claude の会話の中) で流しても同じになるよう、始めに GIT_CONFIG_*・
# GH_*・GITLAB_HOST・PJP_PUBLIC_VOCAB*・DOTFILES_PRIVATE_DIR を外す。
#
# ## 確かめること
#
#   CLI (check・mark):
#   - check は使った一覧・1 段目の当たり (場所と一覧の何行目か。語そのものは出さない)・項目ごとの印の有無 (済・未と 40 桁の SHA か
#     64 桁の鍵) を出し、当たりがあれば終了コード 1、使い方の誤りは 2。当たりがあるときは commit の件名を出さない。rev を渡さなければ
#     今の branch の push 先の remote の追跡 ref から辿れない commit、渡せば rev-list の範囲
#   - mark は当たりがあれば印を付けずに 1 で終わり、無ければ commit・文・ファイルの印を付ける。--text-file の印は、末尾の改行と CRLF の
#     違う同じ文 (--text "$(cat f)") にも効く
#   - 1 段目: ASCII の大文字小文字を区別しない。英字の語は長い語の一部 (前後に英数字・_) には当てず、- や空白で区切れば当てる。日本語の語は
#     文の中でも当てる。一覧の頭の BOM・前後の空白・空行・# の行は飛ばす。commit の message・足した行・ファイルの名前を見て、消した行は見ない。
#     ファイルの名前に当たったら、そのファイルの場所をパスでなく「N 個目のファイル」で書く
#   - 一覧の置き場は PJP_PUBLIC_VOCAB_DENY → DOTFILES_PRIVATE_DIR → ghq root → ~/ghq の順。PJP_PUBLIC_VOCAB_DENY を渡したら無くてもほかを
#     探さない。一覧が無ければ「なし」と探した所を出し、1 段目を飛ばす
#
#   hook (git push):
#   - public な repo へ印の無い commit を押すと止め、行き先・commit の短い SHA と件名・どうするかの文 (検査するかを聞かずに skill で検査し、
#     印を付けて打ち直す・怪しいものが見つかったら聞く・通す口はユーザーが言ったときだけ・まとめて押す・CI 委任と各 push 前の確かめ) を返す
#     (全文で比べる)。公開範囲は push 先を github.com を付けて 1 回だけ引く。印があれば通す。検査しても通らないとき (印のファイルを
#     読めない・asset の名前が glob で読めない) は、検査の前に直すよう返す
#   - 印を付けられない操作 (「いつも聞く」の項目) だけなら、検査でなく、出してよいかを聞くよう返す。印を付けられるものも一緒なら両方を返し、
#     印が付いた後は聞く方だけを返す。1 段目の当たりと、確かめられないものの文には、検査を流す文を出さない
#   - PJP_PUBLIC_VOCAB=skip (頭・env の引数) は印を問わず通し、ほかの値は通さない。private・internal は引いて黙る。押すものが無い
#     push・削除・--dry-run・--help・手元の path への push・git stash push・echo の中・github.com と GitLab でない host は、公開範囲も
#     引かずに黙る
#   - 1 段目の当たりは skip では通さず、allow でだけ通す。一覧が無ければ止める文で知らせる。公開範囲を引けない (gh が落ちる) と止め、public とみて検査するよう返す
#   - 同じコマンドの前の方に、読むだけと分からないコマンド (git commit・switch・reset・merge -n・branch -f・branch -u・remote set-url・
#     remote add・config の書き込み・fetch の <src>:<dst>・build の script) があれば、push は確かめられないとして止め、skip でも通さず
#     allow でだけ通す。同じコマンドで足す remote (まだ無い名前) への push は、押す先が決まらないとして止める。手元の path への push は黙る。git status・fetch・add・config --get・remote -v・branch -d・tag <名前> の後の push は見る。押す commit が
#     1000 個を超えると allow でだけ通す。押す先でない remote にある commit は、その remote が public (upstream) なら数えず、private なら
#     数える。refspec の :・push.default=matching は branch を全部見る。包むコマンド (timeout・bash -c・cd・git -C・git gh・env -S・
#     sudo VAR=値・mise exec --) の中も見る。ssh の別名 (ssh -G。gitlab を名前に含む別名も) と ssh.github.com も解く
#
#   hook (gh・glab):
#   - gh pr create (new も)・comment・review・merge・close・reopen と gh issue のタイトル・本文・コメント (--body-file・$(cat …)・-F - の
#     heredoc) は、印があれば通し、無ければ止める。タイトルも本文も無い (--fill・--approve だけ・件名の無い merge・コメントの無い close・
#     --dry-run) は黙る。-R の private な repo は引いて黙る。同じコマンドの前の方で sed -i・cp で書き換えうる本文のファイルは止め、
#     cat > f <<EOF で書いた本文と、git push の後の gh は見る
#   - gh release の notes と asset (#label を外したファイル)、gh api の POST・PUT の -f・--input (GET・DELETE・graphql・repos/ の外は黙る。
#     {owner}/{repo} は dir の repo)、gh repo create --public (説明と --push の commit。--private と、出すものの無いものは黙る)、
#     gh repo edit --visibility public (いつも聞く。skip で通す) と -d、--public=true・--template、gh api の visibility=public・private=false と
#     user/repos への書き込みを見る
#   - GitLab の push と glab mr・issue の文は、資格情報なしの curl (project の path を URL encode) で 200 なら止め、404 なら黙る。curl が
#     落ちた・無いとき・403 のときは止める。glab の -m は note・comment と merge のときだけ本文で (-m が無い note は stdin)、つなげた短い
#     フラグ・mr new・issue comment も読み、mr create --push は押す commit を見る
#
#   そのほか:
#   - 64 KB を超えるコマンドは中を読まず、push か gh・glab の出すコマンドがあれば止め、allow でだけ通す。無ければ黙る。git の多い長い
#     1 行 (180 KB) も 5 秒より前に返す
#   - Bash 以外・壊れた入力・空の入力は黙り、いつも exit 0。止める出力は permissionDecision が deny の 1 行の JSON だけ

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../files/claude/hooks/public-vocab-guard.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/public-vocab-guard-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

# compgen は readline の無い bash (Nix のサンドボックスの bash) に無いので、名前の頭で引く形を使う
for v in ${!GIT_CONFIG_@} ${!GH_@} ${!PJP_PUBLIC_VOCAB@} GITLAB_HOST DOTFILES_PRIVATE_DIR XDG_STATE_HOME; do
  unset "${v}"
done
export HOME="${work}/home" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL="${work}/empty.gitconfig"
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.com
export XDG_STATE_HOME="${work}/state"
mkdir -p "${HOME}" "${work}/bin" "${XDG_STATE_HOME}"
: >"${GIT_CONFIG_GLOBAL}"
marks="${XDG_STATE_HOME}/pjp-public-vocab/marks"

# 禁止語の一覧の見本 (架空の語だけ)。3 行目・4 行目・6 行目が語
deny="${work}/deny.txt"
cat >"${deny}" <<'EOF'
# 試験の見本 (架空の語)

zorblax
架空商事
   # 字下げした # の行も飛ばす
  Quuxcorp
EOF
export PJP_PUBLIC_VOCAB_DENY="${deny}"

# 偽の gh: gh repo view [<[host/]owner/repo>] --json … だけに答える。公開範囲は FAKE_GH_VIS (owner/repo=VIS を空白で区切る。名前は
# 小文字)。repo を渡さないときは cwd の origin の owner/repo。FAKE_GH_MODE=fail は未ログインの形で落ちる
cat >"${work}/bin/gh" <<EOF
#!${BASH}
printf '%s\n' "\$*" >>"${work}/gh.log"
[[ \$1 == repo && \$2 == view ]] || { echo "fake gh: \$*" >&2; exit 2; }
if [[ \${FAKE_GH_MODE:-} == fail ]]; then
  echo 'To get started with GitHub CLI, please run:  gh auth login' >&2
  exit 4
fi
shift 2
target=""
[[ \${1-} == --json ]] || target=\$1
if [[ -z \${target} ]]; then
  u=\$(git remote get-url origin 2>/dev/null) || u=""
  u=\${u%.git}
  target=\${u#*github.com[:/]}
fi
case \${target} in
  github.com/*) target=\${target#github.com/} ;;
  */*/*) echo "none of the git remotes configured for this repository point to a known GitHub host" >&2; exit 1 ;;
esac
want=\${target,,}
for kv in \${FAKE_GH_VIS:-}; do
  if [[ \${kv%%=*} == "\${want}" ]]; then
    printf '{"nameWithOwner":"%s","visibility":"%s"}\n' "\${target}" "\${kv#*=}"
    exit 0
  fi
done
echo "GraphQL: Could not resolve to a Repository with the name '\${target}'. (repository)" >&2
exit 1
EOF
# 偽の curl: 最後の引数の URL の https:// の後ろを FAKE_CURL (<host/path>=<HTTP の状態> を空白で区切る) で引き、-w の %{http_code} の
# 形で状態を出す。無ければ 404。FAKE_CURL_MODE=fail は名前を引けない形 (終了コード 6) で落ちる
cat >"${work}/bin/curl" <<EOF
#!${BASH}
printf '%s\n' "\$*" >>"${work}/curl.log"
if [[ \${FAKE_CURL_MODE:-} == fail ]]; then
  echo "curl: (6) Could not resolve host" >&2
  exit 6
fi
url=\${*: -1}
key=\${url#http*://}
for kv in \${FAKE_CURL:-}; do
  if [[ \${kv%=*} == "\${key}" ]]; then
    printf '%s' "\${kv##*=}"
    exit 0
  fi
done
printf '404'
EOF
# 偽の ssh: ssh -G <host> だけに答える。FAKE_SSH_HOSTS (<別名>=<host> を空白で区切る) にあればその host、無ければ別名のまま
cat >"${work}/bin/ssh" <<EOF
#!${BASH}
printf '%s\n' "\$*" >>"${work}/ssh.log"
[[ \$1 == -G ]] || exit 255
h=\$2
for kv in \${FAKE_SSH_HOSTS:-}; do
  [[ \${kv%%=*} == "\${h}" ]] && h=\${kv#*=}
done
printf 'user git\nhostname %s\nport 22\n' "\${h}"
EOF
chmod +x "${work}/bin/gh" "${work}/bin/curl" "${work}/bin/ssh"
export PATH="${work}/bin:${PATH}"
export FAKE_GH_VIS="pollenjp/dotfiles=PUBLIC pollenjp/secret=PRIVATE acme/inner=INTERNAL acme/open=PUBLIC"
export FAKE_CURL="gitlab.com/api/v4/projects/grp%2Fsub%2Fproj=200 gitlab.example.com/api/v4/projects/team%2Fopen=200 gitlab.com/api/v4/projects/grp%2Fcdn=403"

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
show() {
  local s=${1//$'\n'/⏎}
  printf '%s' "${s:0:100}"
}

# new_repo <名前> [<origin の URL>]: init の commit を origin/main に置き、branch feat に移った repo を作る
new_repo() {
  local r="${work}/$1"
  git init -q -b main "${r}"
  git -C "${r}" remote add origin "${2:-https://github.com/pollenjp/dotfiles.git}"
  git -C "${r}" commit -q --allow-empty -m "init"
  git -C "${r}" update-ref refs/remotes/origin/main HEAD
  git -C "${r}" switch -q -c feat
  printf '%s' "${r}"
}
# commit_file <repo> <path> <中身> <message>: ファイルを書いて commit する
commit_file() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s' "$3" >"$1/$2"
  git -C "$1" add -- "$2"
  git -C "$1" commit -q -m "$4"
}
commit_in() {
  git -C "$1" commit -q --allow-empty -m "$2"
}
sha_of() {
  git -C "$1" rev-parse "${2:-HEAD}"
}

# --- CLI

# cli <dir> <引数>…: dir で CLI を流し、出力を ${work}/out、終了コードを ${work}/rc に置く
cli() {
  local d=$1
  shift
  (cd -- "${d}" && bash "${script}" "$@") >"${work}/out" 2>"${work}/err"
  echo $? >"${work}/rc"
}
out_has() {
  local s=$1
  [[ $(cat "${work}/out") == *"${s}"* ]]
}
cli_detail() {
  echo "rc=$(cat "${work}/rc") out=$(cat "${work}/out") err=$(cat "${work}/err")"
}
# expect_cli <説明> <終了コード> <出力に含む文>… [-- <出力に含まない文>…]
expect_cli() {
  local what=$1 want=$2 s missing="" extra="" neg=0
  shift 2
  for s in "$@"; do
    if [[ ${s} == -- ]]; then
      neg=1
      continue
    fi
    if ((neg)); then
      out_has "${s}" && extra+="「${s}」"
    else
      out_has "${s}" || missing+="「${s}」"
    fi
  done
  if [[ $(cat "${work}/rc") == "${want}" && -z ${missing} && -z ${extra} ]]; then
    ok "${what}"
  else
    ng "${what}" "無い: ${missing} / 有ってはならない: ${extra} / $(cli_detail)"
  fi
}

echo "== public-vocab-guard.sh: CLI の 1 段目と印"

r=$(new_repo c1)
commit_in "${r}" "feat: ok"
commit_file "${r}" "notes.md" $'一行目\nここは架空商事の話\n' "docs: notes"
bad=$(sha_of "${r}")
cli "${r}" check
expect_cli "check: 足した行の当たりを、場所と一覧の行で出し、語を出さない" 1 \
  "一覧: ${deny}" "commit ${bad:0:7} の notes.md の 2 行目 (一覧の 4 行目)" -- "架空商事"
cli "${r}" mark
expect_cli "mark: 当たりがあれば印を付けない" 1 "印を付けなかった"
if [[ ! -s ${marks} ]]; then ok "mark: 当たりのときは印のファイルに書かない"; else ng "mark: 当たりのときは印のファイルに書かない" "$(cat "${marks}")"; fi

git -C "${r}" reset -q --hard HEAD~1
commit_file "${r}" "notes.md" $'一行目\nふつうの話\n' "docs: notes"
good=$(sha_of "${r}")
ok1=$(sha_of "${r}" HEAD~1)
cli "${r}" check
expect_cli "check: 当たりが無ければ 0 で、印の無い commit を 40 桁で並べる" 0 \
  "1 段目: 当たりなし" "未 commit ${good} docs: notes" "未 commit ${ok1} feat: ok"
cli "${r}" mark
expect_cli "mark: 当たりが無ければ印を付ける" 0 "印を付けた"
cli "${r}" check
expect_cli "check: 付けた印を済と出す" 0 "済 commit ${good} docs: notes" "済 commit ${ok1} feat: ok"
if [[ $(grep -c '^commit ' "${marks}") == 2 ]]; then ok "印のファイルに commit の行が 2 つ"; else ng "印のファイルに commit の行が 2 つ" "$(cat "${marks}")"; fi
cli "${r}" check origin/main..HEAD~1
expect_cli "check: rev の範囲を渡せば、その範囲だけを見る" 0 "済 commit ${ok1}" -- "${good}"

printf '本文の一行目\n\n- 項目\n\n\n' >"${r}/body.md"
printf '本文の一行目\r\n\r\n- 項目\r\n' >"${r}/crlf.md"
cli "${r}" mark --text-file body.md --text 'feat: タイトル'
expect_cli "mark: --text-file と --text の文に印を付ける" 0 "印を付けた"
cli "${r}" check --text "$(cat "${r}/body.md")" --text 'feat: タイトル  '
expect_cli "check: 末尾の改行・空白の違う同じ文にも印が効く" 0 "済 text" -- "未 text"
cli "${r}" check --text-file crlf.md
expect_cli "check: CRLF の同じ文にも印が効く" 0 "済 text" -- "未 text"
cli "${r}" check --text 'feat: 別のタイトル'
expect_cli "check: 違う文は未" 0 "未 text"
printf '\x89PNG\r\n\x1a\n\0zz' >"${r}/shot.png"
cli "${r}" mark --file shot.png
expect_cli "mark: --file のファイルに印を付ける" 0 "印を付けた"
cli "${r}" check --file shot.png
expect_cli "check: ファイルの印を済と出す" 0 "済 file"

for t in 'ZORBLAX が来た' 'see zorblax-1' 'x zorblax' 'これは架空商事の資料' 'quuxcorp.example'; do
  cli "${r}" check --text "${t}"
  expect_cli "1 段目: 当てる: ${t}" 1 "--text の 1 個目 (一覧の"
done
for t in 'zorblaxes' 'xzorblax' 'x_zorblax' 'zorblax2' '架空' 'Quux corp' '# 字下げした # の行も飛ばす'; do
  cli "${r}" check --text "${t}"
  expect_cli "1 段目: 当てない: ${t}" 0 "1 段目: 当たりなし"
done
cli "${r}" check --text $'一行目\n二行目の zorblax'
expect_cli "1 段目: 複数行の文は行の番号を書く" 1 "--text の 1 個目の 2 行目 (一覧の 3 行目)"

r=$(new_repo c2)
commit_file "${r}" "docs/zorblax-notes.md" $'a\nzorblax\n' "docs: x"
s=$(sha_of "${r}")
commit_in "${r}" $'fix: y\n\nquuxcorp の件'
s2=$(sha_of "${r}")
git -C "${r}" rm -q docs/zorblax-notes.md
git -C "${r}" commit -q -m "chore: 消す"
commit_in "${r}" "feat: add zorblax integration"
s3=$(sha_of "${r}")
cli "${r}" check
expect_cli "1 段目: ファイルの名前の当たりはパスを出さず、そのファイルの場所も N 個目で書く。当たりがあれば件名を出さない" 1 \
  "commit ${s:0:7} の 1 個目のファイルの名前 (一覧の 3 行目)" "commit ${s:0:7} の 1 個目のファイルの 2 行目 (一覧の 3 行目)" \
  "commit ${s2:0:7} の message の 3 行目 (一覧の 6 行目)" "commit ${s3:0:7} の message の 1 行目 (一覧の 3 行目)" "未 commit ${s3}" \
  -- "docs/zorblax" "chore: 消す の" "zorblax integration" "chore: 消す"

cli "${r}" check --text x
expect_cli "使った一覧を出す" 0 "一覧: ${deny}"
printf '\xef\xbb\xbfzorblax\n' >"${work}/deny-bom.txt"
(cd "${r}" && PJP_PUBLIC_VOCAB_DENY="${work}/deny-bom.txt" bash "${script}" check --text zorblax) >"${work}/out" 2>"${work}/err"
echo $? >"${work}/rc"
expect_cli "一覧の頭の BOM を外して読む" 1 "--text の 1 個目 (一覧の 1 行目)"
(cd "${r}" && PJP_PUBLIC_VOCAB_DENY="${work}/none.txt" bash "${script}" check --text zorblax) >"${work}/out" 2>"${work}/err"
echo $? >"${work}/rc"
expect_cli "PJP_PUBLIC_VOCAB_DENY の先が無ければ、ほかを探さず一覧なし" 0 "一覧: なし (探した所: ${work}/none.txt)" "1 段目: 飛ばした"

# 一覧の置き場の順: DOTFILES_PRIVATE_DIR → ghq root → ~/ghq
mkdir -p "${work}/dp/public-vocab" "${work}/ghqroot/github.com/pollenjp/dotfiles-private/public-vocab" \
  "${HOME}/ghq/github.com/pollenjp/dotfiles-private/public-vocab"
cp "${deny}" "${work}/dp/public-vocab/deny.txt"
cp "${deny}" "${work}/ghqroot/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt"
cp "${deny}" "${HOME}/ghq/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt"
printf '#!%s\nprintf "%%s\\n" "%s"\n' "${BASH}" "${work}/ghqroot" >"${work}/bin/ghq"
chmod +x "${work}/bin/ghq"
(cd "${r}" && env -u PJP_PUBLIC_VOCAB_DENY DOTFILES_PRIVATE_DIR="${work}/dp" bash "${script}" check --text x) >"${work}/out" 2>"${work}/err"
echo $? >"${work}/rc"
expect_cli "DOTFILES_PRIVATE_DIR の一覧を先に使う" 0 "一覧: ${work}/dp/public-vocab/deny.txt"
(cd "${r}" && env -u PJP_PUBLIC_VOCAB_DENY bash "${script}" check --text x) >"${work}/out" 2>"${work}/err"
echo $? >"${work}/rc"
expect_cli "次に ghq root の一覧を使う" 0 "一覧: ${work}/ghqroot/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt"
rm -f "${work}/bin/ghq"
(cd "${r}" && env -u PJP_PUBLIC_VOCAB_DENY bash "${script}" check --text x) >"${work}/out" 2>"${work}/err"
echo $? >"${work}/rc"
expect_cli "ghq が無ければ ~/ghq の一覧を使う" 0 "一覧: ${HOME}/ghq/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt"
rm -rf "${HOME}/ghq"

cli "${r}" bogus
expect_cli "知らないサブコマンドは終了コード 2" 2
cli "${r}" check --text-file "${work}/no-such-file"
expect_cli "読めない --text-file は終了コード 2" 2

# --- hook

# pre <コマンド> [<cwd>] [NAME=VALUE…]: PreToolUse の入力で流す (NAME=VALUE は hook の env に足す)。偽物の記録は空にする
pre() {
  local cmd=$1 cwd=${2:-${repo}}
  shift
  (($# > 0)) && shift
  # コマンドは stdin で渡す (1 つの引数の長さの上限の 128 KB を超えると jq が起きず、空の入力で「黙る」を見ることになる)
  printf '%s' "${cmd}" | jq -Rsc --arg d "${cwd}" \
    '{session_id: "s", hook_event_name: "PreToolUse", tool_name: "Bash", tool_input: {command: ., description: "d"}, cwd: $d}' \
    >"${work}/in"
  : >"${work}/gh.log"
  : >"${work}/curl.log"
  env "$@" bash "${script}" <"${work}/in" >"${work}/stdout" 2>"${work}/stderr"
  echo $? >"${work}/rc"
}
silent() {
  [[ ! -s ${work}/stdout && $(cat "${work}/rc") == 0 ]]
}
denied_shape='[["hookSpecificOutput"],["hookEventName","permissionDecision","permissionDecisionReason"],"PreToolUse","deny"]'
denied() {
  local got
  got=$(jq -c '[keys, (.hookSpecificOutput | keys), .hookSpecificOutput.hookEventName, .hookSpecificOutput.permissionDecision]' \
    "${work}/stdout" 2>/dev/null)
  [[ $(cat "${work}/rc") == 0 && $(wc -l <"${work}/stdout") == 1 && ${got} == "${denied_shape}" ]]
}
reason() {
  jq -r '.hookSpecificOutput.permissionDecisionReason // empty' "${work}/stdout" 2>/dev/null
}
calls() {
  wc -l <"${work}/$1.log"
}
detail() {
  echo "rc=$(cat "${work}/rc") stdout=$(cat "${work}/stdout") stderr=$(cat "${work}/stderr") gh=$(tr '\n' ';' <"${work}/gh.log") curl=$(tr '\n' ';' <"${work}/curl.log")"
}
expect_deny() {
  pre "$@"
  if denied; then
    ok "止める: $(show "$1")"
  else
    ng "止める: $(show "$1")" "$(detail)"
  fi
}
# expect_allow: 黙って通し、gh も curl も呼ばない
expect_allow() {
  pre "$@"
  if silent && [[ $(calls gh) == 0 && $(calls curl) == 0 ]]; then
    ok "通す: $(show "$1")"
  else
    ng "通す: $(show "$1")" "$(detail)"
  fi
}
# expect_allow_after_gh: 公開範囲を引いてから黙って通す
expect_allow_after_gh() {
  pre "$@"
  if silent && [[ $(calls gh) -ge 1 || $(calls curl) -ge 1 ]]; then
    ok "公開範囲を引いて通す: $(show "$1")"
  else
    ng "公開範囲を引いて通す: $(show "$1")" "$(detail)"
  fi
}
# expect_reason <説明> <コマンド> <cwd> <理由に含む文>… [-- <理由に含まない文>…]
expect_reason() {
  local what=$1 cmd=$2 cwd=$3 r s missing="" extra="" neg=0
  shift 3
  pre "${cmd}" "${cwd}"
  r=$(reason)
  for s in "$@"; do
    if [[ ${s} == -- ]]; then
      neg=1
      continue
    fi
    if ((neg)); then
      [[ ${r} == *"${s}"* ]] && extra+="「${s}」"
    else
      [[ ${r} == *"${s}"* ]] || missing+="「${s}」"
    fi
  done
  if denied && [[ -z ${missing} && -z ${extra} ]]; then
    ok "${what}"
  else
    ng "${what}" "無い: ${missing} / 有ってはならない: ${extra} / $(detail)"
  fi
}

# expect_text <説明> <コマンド> <cwd> <理由の全文>: 理由が 1 字も違わないか。同じ例を Rust の写しにも流すので、2 つの版の文が同じことも守る
expect_text() {
  pre "$2" "$3"
  if denied && [[ $(reason) == "$4" ]]; then
    ok "$1"
  else
    ng "$1" "$(diff <(printf '%s\n' "$4") <(reason)) / $(detail)"
  fi
}
# 印の無いものを止める文 (頭と、どうするかの段の行。出る順)。how_nofile は読めないファイルがあるとき、how_vis は行き先の公開範囲を引けない
# とき、how_check と how_push は検査して印を付けられるものがあるとき、how_text はその中に文 (タイトル・本文など) があるとき、how_ask は印を
# 付けられない操作 (「いつも聞く」の項目) があるときに出る
need_head="[public-vocab-guard] public な repo へ、public 語彙の検査の印が無いものを出そうとしたので止めた。"
how_nofile="- 読めないファイルは検査できない。検査の前に、パスを直すか、glob や変数を使わずに 1 つずつ名前を書いて打ち直す"
how_vis="- 公開範囲を確かめられない行き先は、public とみて検査する。わけ (上の見出し) が時間切れや通信の失敗なら、検査の前に打ち直す (private と分かれば、検査なしで通る)"
how_check="- 検査するかを聞かずに、skill pjp-public-vocab-check の手順で検査する (subagent が差分・commit の message・画像・本文を読む)。怪しい語や画像が無ければ、印を付けて、同じコマンドを打ち直す
- 怪しい語や画像が見つかったら (読み切れないものも)、ユーザーに (指揮役から任された子の会話なら、聞く文を書いて止まり、指揮役に) 見せて、直すか出してよいかを聞く
- 検査を飛ばすのは、ユーザーが今回はしないと言ったときだけ。コマンドの頭に PJP_PUBLIC_VOCAB=skip を付けて打ち直す (自分の判断では付けない。禁止語の一覧との突き合わせは skip でも流す)"
how_text="- 本文はファイルに書いて --body-file で渡すと、skill がそのファイルを確かめて印を付けられる"
how_push="- public な repo への push は、不要な細かい push を避け、commit を手元に積んで PR を出すとき (と CI やレビューの直しを出すとき) にまとめて押す (印の無い push のたびに、検査の時間と費用がかかる。重いテストの全体は、CI で同じものが走るなら手元で流さず CI に任せ、語彙・秘密の確かめは各 push の前に毎回手元で行う)"
how_ask="- 「いつも聞く」の項目は、検査しても印を付けられない。ユーザーに (指揮役から任された子の会話なら、聞く文を書いて止まり、指揮役に) 出してよいかを聞き、よいと言われたときだけ、コマンドの頭に PJP_PUBLIC_VOCAB=skip を付けて打ち直す (自分の判断では付けない。skip は検査も飛ばすので、ほかの項目の検査は先に済ませる)"

echo "== public-vocab-guard.sh: hook の git push"

repo=$(new_repo p1)
commit_in "${repo}" "feat: a"
commit_in "${repo}" "feat: b"
b=$(sha_of "${repo}")
a=$(sha_of "${repo}" HEAD~1)
expect_text "印の無い commit の push: 行き先・commit と、聞かずに検査して印を付け、打ち直す手順を返す" "git push -u origin feat" "${repo}" \
  "${need_head}

git push → pollenjp/dotfiles (public な repo):
- commit ${b:0:7}「feat: b」
- commit ${a:0:7}「feat: a」

どうするか:
${how_check}
${how_push}"
if [[ $(cat "${work}/gh.log") == "repo view github.com/pollenjp/dotfiles --json nameWithOwner,visibility" ]]; then
  ok "push 先の repo を github.com を付けて 1 回だけ引く"
else
  ng "push 先の repo を github.com を付けて 1 回だけ引く" "$(detail)"
fi
cli "${repo}" mark
expect_allow_after_gh "git push -u origin feat"
commit_in "${repo}" "feat: c"
c=$(sha_of "${repo}")
expect_reason "印の無い commit だけを並べる" "git push" "${repo}" "commit ${c:0:7}「feat: c」" -- "feat: b"
expect_allow_after_gh "PJP_PUBLIC_VOCAB=skip git push"
expect_allow_after_gh "env PJP_PUBLIC_VOCAB=skip git push origin feat"
expect_deny "PJP_PUBLIC_VOCAB=1 git push"
expect_deny "PJP_PUBLIC_VOCAB=skip true && git push"
for cmd in "git push origin feat" "git push origin HEAD:refs/heads/x" "git push --force-with-lease origin feat" \
  "git -C ${repo} push" "cd ${repo} && git push" "timeout 60 git push" "bash -c 'git push origin feat'" "git gh push" \
  "git push https://github.com/pollenjp/dotfiles.git feat" "git push --all origin" "git push origin :" "git push origin +:" \
  "git -c push.default=matching push origin" "env -S 'git push origin feat'" "sudo FOO=1 git push" "mise exec -- git push" \
  "mise x node@20 -- git push" "git status && git fetch -q && git push"; do
  expect_deny "${cmd}" "${repo}"
done
pre "git -C ${repo} push" "${work}"
if denied; then ok "git -C の先の repo を見る (cwd は repo の外)"; else ng "git -C の先の repo を見る (cwd は repo の外)" "$(detail)"; fi
for cmd in "git push origin main" "git push origin :feat" "git push --delete origin feat" "git push -d origin feat" \
  "git push --dry-run" "git push -n origin feat" "git push --help" "git push ../bare.git feat" "git push /tmp/bare.git feat" \
  "git stash push -m x" "git log --grep push" "echo git push" "git status"; do
  expect_allow "${cmd}" "${repo}"
done
git -C "${repo}" update-ref refs/remotes/origin/feat HEAD
expect_allow "git push" "${repo}"

# 同じコマンドの前の方で、押す commit・branch・押す先を変えうるコマンド (読むだけと分からないもの)
expect_reason "同じコマンドの git commit の後の push は確かめられないとして止め、分けて打つよう返す" \
  "git commit -q --allow-empty -m 'fix: x' && git push" "${repo}" "同じコマンドの前の方" "分けて打つ" "PJP_PUBLIC_VOCAB=allow" \
  -- "検査するかを聞かずに"
for cmd in "git commit --amend --no-edit && git push -f" "git pull --rebase origin main && git push" "git switch -q main && git push" \
  "git checkout -q main && git push origin HEAD" "git reset -q --hard HEAD && git push -f origin feat" "git merge -n main && git push" \
  "./build.sh && git push" "git commit -q --allow-empty -m 'fix: x' && PJP_PUBLIC_VOCAB=skip git push" \
  "git branch -f feat2 HEAD && git push origin feat2" "git remote set-url origin https://github.com/acme/open.git && git push"; do
  expect_deny "${cmd}" "${repo}"
done
expect_allow "git commit -q --allow-empty -m 'fix: x' && PJP_PUBLIC_VOCAB=allow git push" "${repo}"
expect_allow "git add -A && git status && git push" "${repo}"
# git config の書き込み・remote の付け足し・branch の upstream の付け替え・fetch の <src>:<dst> は、押す先や押す commit を変えうる
for cmd in "git config --type=bool remote.origin.mirror true && git push" \
  "git remote -v add up https://github.com/acme/open.git && git push up" "git branch -u up/main && git push" \
  "git branch --set-upstream-to=up/main && git push" "git fetch up main:feat && git push origin feat"; do
  expect_deny "${cmd}" "${repo}"
done
expect_reason "同じコマンドで足す remote へ押すと、押す先が決まらないとして止める" \
  "git remote add pub https://github.com/acme/open.git && git push -u pub main" "${repo}" "pub (公開範囲を確かめられない" \
  "押す先が決まっていない" "分けて打つ"
expect_allow "git commit -q --allow-empty -m 'fix: x' && git push ../elsewhere main" "${repo}"
expect_allow "git config --get remote.origin.url && git config get user.name && git remote -v && git remote get-url origin && git push" "${repo}"
expect_allow "git fetch https://github.com/acme/open.git main && git fetch --all && git branch -d old && git tag v1 && git push" "${repo}"

# 公開範囲
r=$(new_repo p2 https://github.com/pollenjp/secret.git)
commit_in "${r}" "feat: x"
expect_allow_after_gh "git push" "${r}"
git -C "${r}" remote set-url origin git@github.com:acme/inner.git
expect_allow_after_gh "git push" "${r}"
git -C "${r}" remote set-url origin https://github.com/acme/open.git
expect_deny "git push" "${r}"
pre "git push" "${r}" FAKE_GH_MODE=fail
if denied && [[ $(reason) == *"公開範囲を確かめられない"* && $(reason) == *"gh auth login"*
  && $(reason) == *$'どうするか:\n'"${how_vis}"$'\n'"${how_check}"* ]]; then
  ok "gh が落ちたら止め、確かめられないわけを書き、public とみて検査するよう返す"
else
  ng "gh が落ちたら止め、確かめられないわけを書き、public とみて検査するよう返す" "$(detail)"
fi
git -C "${r}" remote set-url origin https://bitbucket.org/acme/open.git
expect_allow "git push" "${r}"
git -C "${r}" remote set-url origin git@gh-work:pollenjp/dotfiles.git
pre "git push" "${r}" FAKE_SSH_HOSTS=gh-work=github.com
if denied && [[ $(cat "${work}/gh.log") == "repo view github.com/pollenjp/dotfiles --json nameWithOwner,visibility" ]]; then
  ok "ssh の別名を ssh -G で github.com に解いて引く"
else
  ng "ssh の別名を ssh -G で github.com に解いて引く" "$(detail)"
fi
git -C "${r}" remote set-url origin ssh://git@ssh.github.com:443/pollenjp/dotfiles.git
expect_deny "git push" "${r}"

# 押す先でない remote にある commit: public な remote (fork の upstream) にあれば数えず、private な remote にあるだけなら数える
r=$(new_repo p6)
git -C "${r}" remote add upstream https://github.com/acme/open.git
git -C "${r}" remote add twin https://github.com/pollenjp/secret.git
commit_in "${r}" "feat: from upstream"
git -C "${r}" update-ref refs/remotes/upstream/main HEAD
commit_in "${r}" "feat: on twin"
t=$(sha_of "${r}")
git -C "${r}" update-ref refs/remotes/twin/feat HEAD
commit_in "${r}" "feat: own"
expect_reason "public な remote にある commit は数えず、private な remote にあるだけの commit は数える" "git push origin feat" "${r}" \
  "commit ${t:0:7}「feat: on twin」" "「feat: own」" -- "feat: from upstream"
if [[ $(cat "${work}/gh.log") == *"repo view github.com/acme/open"* && $(cat "${work}/gh.log") == *"repo view github.com/pollenjp/secret"* ]]; then
  ok "ほかの remote の公開範囲を引いて決める"
else
  ng "ほかの remote の公開範囲を引いて決める" "$(detail)"
fi
cli "${r}" check
expect_cli "CLI の既定は、push 先の remote (origin) の追跡 ref だけを外す" 0 "未 commit ${t}" "feat: from upstream"

# 1 段目
r=$(new_repo p3)
commit_file "${r}" "a.txt" $'ok\nquuxcorp\n' "feat: a"
s=$(sha_of "${r}")
expect_reason "1 段目の当たりは場所だけを書き、語を書かない" "git push" "${r}" \
  "禁止語の一覧 (${deny})" "commit ${s:0:7} の a.txt の 2 行目 (一覧の 6 行目)" "PJP_PUBLIC_VOCAB=allow" "自分の判断では付けない" \
  -- "quuxcorp" "Quuxcorp" "検査するかを聞かずに"
expect_deny "PJP_PUBLIC_VOCAB=skip git push" "${r}"
expect_allow "PJP_PUBLIC_VOCAB=allow git push" "${r}"
cli "${r}" mark
expect_deny "git push" "${r}"
r=$(new_repo p4)
commit_in "${r}" "feat: x"
pre "git push" "${r}" PJP_PUBLIC_VOCAB_DENY="${work}/none.txt"
if denied && [[ $(reason) == *"禁止語の一覧が無い"* && $(reason) == *"${work}/none.txt"* ]]; then
  ok "一覧が無ければ止める文で知らせる (探した所も)"
else
  ng "一覧が無ければ止める文で知らせる (探した所も)" "$(detail)"
fi

# 印のファイルを読めない (検査しても印が効かないので、先に直させる)。root は読めてしまうので飛ばす
mkdir -p "${work}/badstate/pjp-public-vocab"
printf 'commit %s 0\n' "$(sha_of "${r}")" >"${work}/badstate/pjp-public-vocab/marks"
pre "git push" "${r}" XDG_STATE_HOME="${work}/badstate"
if silent; then ok "印のファイルを読めれば通す"; else ng "印のファイルを読めれば通す" "$(detail)"; fi
chmod 000 "${work}/badstate/pjp-public-vocab/marks"
if [[ -r ${work}/badstate/pjp-public-vocab/marks ]]; then
  echo "  skip 印のファイルを読めないときの文 (root で流しているので読める)"
else
  pre "git push" "${r}" XDG_STATE_HOME="${work}/badstate"
  if denied && [[ $(reason) == *"印のファイル (${work}/badstate/pjp-public-vocab/marks) を読めないので、印は無いものとして扱った"*
    && $(reason) == *"先に読み書きできるように直す"* ]]; then
    ok "印のファイルを読めなければ止め、検査の前に直すよう返す"
  else
    ng "印のファイルを読めなければ止め、検査の前に直すよう返す" "$(detail)"
  fi
  pre "gh repo edit --visibility public --accept-visibility-change-consequences" "${r}" XDG_STATE_HOME="${work}/badstate"
  if denied && [[ $(reason) != *"印のファイル"* ]]; then
    ok "印を引かない操作だけなら、印のファイルを読めないことを知らせない"
  else
    ng "印を引かない操作だけなら、印のファイルを読めないことを知らせない" "$(detail)"
  fi
fi
chmod 600 "${work}/badstate/pjp-public-vocab/marks"

# 1000 個を超える commit (fast-import で作る)
r=$(new_repo p5)
{
  for i in $(seq 1 1001); do
    printf 'commit refs/heads/feat\ncommitter t <t@example.com> %d +0000\ndata <<END\nc%d\nEND\n' "$((1700000000 + i))" "${i}"
    ((i == 1)) && printf 'from refs/heads/feat^0\n'
  done
} | git -C "${r}" fast-import --quiet
expect_reason "押す commit が 1000 個を超えると止める" "git push" "${r}" "1000 個を超える"
expect_deny "PJP_PUBLIC_VOCAB=skip git push" "${r}"
expect_allow "PJP_PUBLIC_VOCAB=allow git push" "${r}"

echo "== public-vocab-guard.sh: hook の gh"

repo=$(new_repo q1)
commit_in "${repo}" "feat: x"
git -C "${repo}" update-ref refs/remotes/origin/feat HEAD
printf '## 概要\n\n- 直した\n' >"${repo}/body.md"
expect_reason "gh pr create のタイトルと本文の印が無ければ止める" "gh pr create --title 'feat: x' --body-file body.md" "${repo}" \
  "gh pr create → pollenjp/dotfiles (public な repo):" "- タイトル" "- 本文"
if [[ $(cat "${work}/gh.log") == "repo view --json nameWithOwner,visibility" ]]; then
  ok "repo を渡していない gh は、dir で gh repo view を 1 回だけ引く"
else
  ng "repo を渡していない gh は、dir で gh repo view を 1 回だけ引く" "$(detail)"
fi
cli "${repo}" mark --text 'feat: x' --text-file body.md
expect_allow_after_gh "gh pr create --title 'feat: x' --body-file body.md"
# shellcheck disable=SC2016 # Bash に打たせるコマンドの文字そのもの
expect_allow_after_gh 'gh pr create --title "feat: x" --body "$(cat body.md)"'
expect_allow_after_gh "gh pr create -t 'feat: x' -F - <<'EOF'
## 概要

- 直した
EOF"
expect_deny "gh pr create --title 'feat: y' --body-file body.md"
expect_reason "同じコマンドの前の方で書き換えうる本文のファイルは、印があっても止める" \
  "sed -i 's/x/y/' body.md && gh pr create --title 'feat: x' --body-file body.md" "${repo}" "分けて打つ" "PJP_PUBLIC_VOCAB=allow"
expect_deny "cp body.md b2.md && gh pr create --title 'feat: x' --body-file b2.md"
expect_allow_after_gh "cat > body.md <<'EOF'
## 概要

- 直した
EOF
gh pr create --title 'feat: x' --body-file body.md"
expect_allow_after_gh "git push && gh pr create --title 'feat: x' --body-file body.md"
expect_allow "gh pr create --fill"
expect_allow "gh pr create --web"
expect_allow_after_gh "gh pr create -R pollenjp/secret --title x --body y"
expect_reason "gh pr comment の本文" "gh pr comment 1 --body 'ありがとう'" "${repo}" "- コメント"
expect_allow "gh pr review 1 --approve"
expect_deny "gh pr review 1 --comment -b 'x'"
expect_allow "gh pr merge 1 --squash"
expect_reason "gh pr merge の件名と本文" "gh pr merge 1 --squash --subject s --body b" "${repo}" "merge の commit の件名" "merge の commit の本文"
expect_deny "gh issue create -t x -b y"
expect_reason "gh pr close のコメント" "gh pr close 1 --comment '閉じる'" "${repo}" "- コメント"
expect_deny "gh issue close 1 -c '閉じる'"
expect_deny "gh issue reopen 1 --comment='開く'"
expect_allow "gh pr close 1"
expect_allow "gh issue close 1 -r 'not planned'"
expect_deny "gh pr new -t x -b y"
expect_deny "gh issue new -t x -b y"
expect_allow "gh pr create --dry-run -t x -b y"
expect_deny "gh issue comment 1 -b y"
expect_deny "gh issue edit 1 --title x"
expect_reason "本文の 1 段目の当たり" "gh pr create -t x --body \$'a\\n架空商事'" "${repo}" "本文の 2 行目 (一覧の 4 行目)" -- "架空商事"
expect_allow "PJP_PUBLIC_VOCAB=allow gh pr create -t x --body zorblax"
for cmd in "gh pr view 1" "gh pr list --search zorblax" "gh issue view 3 --comments" "echo gh pr create -t x" \
  "grep 'gh pr create' notes.md"; do
  expect_allow "${cmd}"
done

# release
printf 'tgz' >"${repo}/a.tgz"
printf 'png' >"${repo}/b.png"
expect_reason "gh release create の notes と asset" "gh release create v1 a.tgz -n 'リリース'" "${repo}" "- notes" "- asset の 1 個目"
cli "${repo}" mark --text 'リリース' --file a.tgz
expect_allow_after_gh "gh release create v1 a.tgz -n 'リリース'"
expect_reason "asset だけでも検査の手順を返す (本文の行は出さない)" "gh release upload v1 b.png" "${repo}" "- asset の 1 個目 (印の鍵 file:" \
  $'どうするか:\n'"${how_check}"$'\n'"${how_push}"
expect_deny "gh release upload v1 'b.png#スクショ'"
expect_reason "glob の asset は読めないので、検査の手順でなく、名前を 1 つずつ書くよう返す" "gh release upload v1 *.tgz" "${repo}" \
  "- asset の 1 個目 (ファイルを読めない)" $'どうするか:\n'"${how_nofile}" -- "検査するかを聞かずに"
expect_reason "読めないファイルと検査するものが両方あれば、先にファイルの名前を直すよう返す" "gh release create v1 *.tgz -n 'お知らせ'" "${repo}" \
  "- notes" "- asset の 1 個目 (ファイルを読めない)" $'どうするか:\n'"${how_nofile}"$'\n'"${how_check}"
cli "${repo}" mark --file b.png
expect_allow_after_gh "gh release upload v1 'b.png#スクショ'"
expect_deny "./build.sh && gh release upload v1 b.png"
expect_deny "printf 'x' > b.png && gh release upload v1 b.png"
printf 'zorblax' >"${repo}/zorblax.png"
expect_reason "asset の名前も 1 段目で見る (名前を書かない)" "gh release upload v1 zorblax.png" "${repo}" "asset の 1 個目の名前 (一覧の 3 行目)" -- "zorblax.png"

# api
expect_reason "gh api の POST のフィールド" "gh api repos/pollenjp/dotfiles/issues/1/comments -f body=hello" "${repo}" \
  "gh api → pollenjp/dotfiles (public な repo):" "- フィールド body"
cli "${repo}" mark --text hello
expect_allow_after_gh "gh api repos/pollenjp/dotfiles/issues/1/comments -f body=hello"
expect_deny "gh api --method PATCH repos/pollenjp/dotfiles/issues/1 -F title=new"
expect_deny "gh api repos/{owner}/{repo}/issues -f title=new"
printf '{"message":"m","content":"eA=="}' >"${repo}/payload.json"
expect_reason "gh api の --input のファイル" "gh api -X PUT repos/pollenjp/dotfiles/contents/x.txt --input payload.json" "${repo}" "- --input のファイル"
cli "${repo}" mark --file payload.json
expect_allow_after_gh "gh api -X PUT repos/pollenjp/dotfiles/contents/x.txt --input payload.json"
printf 'field' >"${repo}/field.txt"
expect_deny "gh api repos/pollenjp/dotfiles/issues -F body=@field.txt"
for cmd in "gh api repos/pollenjp/dotfiles/issues" "gh api -X DELETE repos/pollenjp/dotfiles/issues/1/labels/x" \
  "gh api graphql -f query='mutation{x}'" "gh api user" "gh api -X PATCH user -f bio=x"; do
  expect_allow "${cmd}"
done
expect_allow_after_gh "gh api repos/pollenjp/secret/issues -f title=x"

# repo create・edit
expect_reason "gh repo create --public の説明" "gh repo create pollenjp/newrepo --public -d '説明の文'" "${repo}" "- repo の説明"
expect_allow "gh repo create pollenjp/newrepo --private -d '説明の文'"
expect_allow "gh repo create pollenjp/newrepo --public"
expect_deny "gh repo create pollenjp/newrepo --public=true -d '説明の文'"
expect_text "gh repo create --public --template はいつも聞く (検査の手順は出さない)" \
  "gh repo create pollenjp/newrepo --public --template acme/inner" "${repo}" "${need_head}

gh repo create → pollenjp/newrepo (public な repo):
- テンプレートの repo の中身が public な repo に写る (印を付けられないので、いつも聞く)

どうするか:
${how_ask}"
expect_reason "印を付けられるもの (説明) も一緒なら、検査の手順と聞く文の両方を返す" \
  "gh repo create pollenjp/newrepo --public --template acme/inner -d '雛形から作る'" "${repo}" "- repo の説明" "- テンプレート" \
  $'どうするか:\n'"${how_check}"$'\n'"${how_text}"$'\n'"${how_push}"$'\n'"${how_ask}"
cli "${repo}" mark --text '雛形から作る'
expect_reason "説明に印が付いた後は、聞く文だけを返す" \
  "gh repo create pollenjp/newrepo --public --template acme/inner -d '雛形から作る'" "${repo}" "- テンプレート" \
  $'どうするか:\n'"${how_ask}" -- "- repo の説明"
expect_allow "PJP_PUBLIC_VOCAB=skip gh repo create pollenjp/newrepo --public --template acme/inner -d '雛形から作る'"
expect_text "gh api で repo を public にする書き込みはいつも聞く (public にする欄の値は、検査するものに数えない)" \
  "gh api -X PATCH repos/pollenjp/secret -f visibility=public" "${repo}" "${need_head}

gh api → pollenjp/secret (public な repo):
- repo を public にする (今までの全部の commit・issue・PR が公開される。印を付けられないので、いつも聞く)

どうするか:
${how_ask}"
expect_reason "public にする書き込みのほかの欄は、検査するものに数える" \
  "gh api -X PATCH repos/pollenjp/secret -F private=false -f description='欄の説明'" "${repo}" "- フィールド description" "public にする" \
  "${how_check}" "${how_ask}" -- "フィールド private"
expect_deny "gh api -X POST user/repos -f name=newrepo"
expect_allow "gh api -X POST user/repos -f name=newrepo -F private=true"
r=$(new_repo q2)
commit_in "${r}" "feat: first"
f=$(sha_of "${r}")
expect_reason "gh repo create --public --push は source の押す commit を見る" "gh repo create pollenjp/newrepo --public --source . --push" "${r}" \
  "commit ${f:0:7}「feat: first」"
expect_reason "gh repo edit --visibility public はいつも聞く (検査の手順は出さない)" \
  "gh repo edit --visibility public --accept-visibility-change-consequences" "${repo}" "public にする" $'どうするか:\n'"${how_ask}"
expect_allow "PJP_PUBLIC_VOCAB=skip gh repo edit --visibility public --accept-visibility-change-consequences"
expect_allow "gh repo edit --visibility private --accept-visibility-change-consequences"
expect_reason "gh repo edit -d の説明" "gh repo edit -d '新しい説明'" "${repo}" "- repo の説明"

echo "== public-vocab-guard.sh: hook の GitLab"

r=$(new_repo g1 https://gitlab.com/grp/sub/proj.git)
commit_in "${r}" "feat: x"
expect_reason "GitLab の public な project への push" "git push" "${r}" "git push → grp/sub/proj (public な repo):"
if [[ $(cat "${work}/curl.log") == *"https://gitlab.com/api/v4/projects/grp%2Fsub%2Fproj" && $(calls gh) == 0 ]]; then
  ok "GitLab は project の path を URL encode して、資格情報なしの curl で引く"
else
  ng "GitLab は project の path を URL encode して、資格情報なしの curl で引く" "$(detail)"
fi
expect_reason "glab mr create のタイトルと説明" "glab mr create -t x -d y" "${r}" "glab mr create → grp/sub/proj (public な repo):" "- タイトル" "- 説明"
expect_reason "glab mr note の -m は本文" "glab mr note 1 -m 'コメントの文'" "${r}" "- コメント"
pre "glab issue create -t x -m v1.0" "${r}"
if denied && [[ $(reason) == *"- タイトル"* && $(reason) != *"コメント"* ]]; then
  ok "glab issue create の -m は milestone (本文にしない)"
else
  ng "glab issue create の -m は milestone (本文にしない)" "$(detail)"
fi
expect_allow "glab mr create --fill" "${r}"
expect_reason "glab issue comment は note の別名" "glab issue comment 1 -m 'コメントの文'" "${r}" "- コメント"
expect_reason "glab mr note は -m が無ければ stdin を本文として読む" "glab mr note 1 <<'EOF'
コメントの文
EOF" "${r}" "- コメント"
expect_deny "glab mr new -t x" "${r}"
expect_reason "glab のつなげた短いフラグ" "glab mr create -tTitle" "${r}" "- タイトル"
expect_reason "glab mr merge の message" "glab mr merge 1 -m 'merge の文'" "${r}" "merge の commit の message"
expect_allow "glab mr merge 1" "${r}"
expect_reason "glab mr create --push は押す commit を見る" "glab mr create --fill --push" "${r}" "commit $(sha_of "${r}" | cut -c1-7)「feat: x」"
expect_allow_after_gh "glab mr create -R grp/priv -t x" "${r}"
pre "glab mr create -R team/open -t x" "${r}" GITLAB_HOST=gitlab.example.com
if denied && [[ $(cat "${work}/curl.log") == *"https://gitlab.example.com/api/v4/projects/team%2Fopen" ]]; then
  ok "glab の -R は GITLAB_HOST の host で引く"
else
  ng "glab の -R は GITLAB_HOST の host で引く" "$(detail)"
fi
git -C "${r}" remote set-url origin git@gitlab.com:grp/priv.git
expect_allow_after_gh "git push" "${r}"
git -C "${r}" remote set-url origin git@gitlab.com-work:grp/sub/proj.git
pre "git push" "${r}" FAKE_SSH_HOSTS=gitlab.com-work=gitlab.com
if denied && [[ $(cat "${work}/curl.log") == *"https://gitlab.com/api/v4/projects/grp%2Fsub%2Fproj" ]]; then
  ok "名前に gitlab を含む ssh の別名も ssh -G で解く"
else
  ng "名前に gitlab を含む ssh の別名も ssh -G で解く" "$(detail)"
fi
git -C "${r}" remote set-url origin https://gitlab.com/grp/cdn.git
expect_reason "GitLab の 403 は public かどうか分からないので止める" "git push" "${r}" "HTTP 403"
git -C "${r}" remote set-url origin https://gitlab.com/grp/sub/proj.git
pre "git push" "${r}" FAKE_CURL_MODE=fail
if denied && [[ $(reason) == *"公開範囲を確かめられない"* ]]; then
  ok "curl が落ちたら止める"
else
  ng "curl が落ちたら止める" "$(detail)"
fi
# curl だけが無い PATH (今の PATH の dir の中身を、curl を除いて 1 つの dir に張る)
mkdir -p "${work}/nocurl"
IFS=: read -r -a path_dirs <<<"${PATH}"
for d in "${path_dirs[@]}"; do
  for f in "${d}"/*; do
    [[ -x ${f} && ${f##*/} != curl && ! -e ${work}/nocurl/${f##*/} ]] && ln -s "${f}" "${work}/nocurl/${f##*/}"
  done
done
pre "git push" "${r}" PATH="${work}/nocurl"
if denied && [[ $(reason) == *"curl が見つからない"* ]]; then
  ok "curl が無ければ止め、見つからないと書く"
else
  ng "curl が無ければ止め、見つからないと書く" "$(detail)"
fi

echo "== public-vocab-guard.sh: 長いコマンドと黙るとき"

repo=$(new_repo l1)
commit_in "${repo}" "feat: x"
long=$(printf 'あいうえおかきくけこ%.0s' $(seq 1 2500))
expect_reason "長いコマンドに git push があれば止める" "cat >/dev/null <<'EOF'
${long}
EOF
git push" "${repo}" "長すぎて" "PJP_PUBLIC_VOCAB=allow"
expect_allow "PJP_PUBLIC_VOCAB=allow true; cat >/dev/null <<'EOF'
${long}
EOF
git push" "${repo}"
expect_allow "cat >/dev/null <<'EOF'
${long}
EOF
git status" "${repo}"
gitline=$(printf 'git x %.0s' $(seq 1 30000))
start=${EPOCHREALTIME/./}
# push の字で頭の前段を通し、中を読まない探し方 (git … push の並びか) に届かせる
pre "echo push ${gitline}" "${repo}"
ms=$(((${EPOCHREALTIME/./} - start) / 1000))
if silent && ((ms < 5000 && $(wc -c <"${work}/in") > 180000)); then
  ok "git の多い長い 1 行 (180 KB) も、黙って 5 秒より前に返す (${ms} ms)"
else
  ng "git の多い長い 1 行 (180 KB) も、黙って 5 秒より前に返す (${ms} ms)" "$(detail)"
fi
r=$(new_repo l2 https://github.com/pollenjp/secret.git)
expect_allow_after_gh "cat >/dev/null <<'EOF'
${long}
EOF
gh pr create -t x -b y" "${r}"

for in in '' 'not json' '{"tool_name":"Write","tool_input":{"file_path":"/tmp/x","content":"git push"}}'; do
  printf '%s' "${in}" | bash "${script}" >"${work}/stdout" 2>"${work}/stderr"
  echo $? >"${work}/rc"
  if silent; then
    ok "黙る: $(show "${in:-(空)}")"
  else
    ng "黙る: $(show "${in:-(空)}")" "$(detail)"
  fi
done

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
