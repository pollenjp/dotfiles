#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-claude-env.sh の振る舞いを、使い捨ての HOME と偽の gh で確かめる。
#
#   bash nix/tests/bootstrap-claude-env.test.sh [<bootstrap-claude-env.sh のパス>]
#
# flake の checks (bootstrap-claude-env-test) が Nix のサンドボックスで流す。CI の
# `nix flake check` もこれを通る。使うのは bash・jq・git・coreutils だけ。
#
# ## 確かめること
#
#   - option の true / false どおりに env の GIT_CONFIG_* を書き直す。true → false で
#     HTTPS の組が消え、管理しない組は順序ごと残り、再実行では変わらない
#   - 状態ファイルの vars (Bash tool の shell の CLAUDE_CODE_SHELL と、feedback の送信を止める
#     CLAUDE_CODE_SEND_FEEDBACK・DISABLE_FEEDBACK_COMMAND と、自動更新を止める DISABLE_AUTOUPDATER・
#     DISABLE_INSTALLATION_CHECKS・FORCE_AUTOUPDATE_PLUGINS と、true のときの CLAUDE_CODE_PLUGIN_PREFER_HTTPS) を
#     env に書き、古い値は置き換える。managedVars にあって vars に無い名前は env から消す
#     (true → false で CLAUDE_CODE_PLUGIN_PREFER_HTTPS が消える)
#   - 登録したときの出力に、書いた vars の行 (feedback の送信を止める env・自動更新を止める env など) を、vars にあるときだけ出す
#   - vars を持たない古い状態ファイル (switch 前) では、GIT_CONFIG_* だけ書き、env の
#     CLAUDE_CODE_SHELL には触れずに switch を促す
#   - CLAUDE_CODE_SHELL のパスが実行できなければ警告する (書くのは止めない)
#   - 状態ファイルが無い・形が違う・settings.json が無いときの扱い
#   - gh が無い / 未ログイン / 設定ファイルに別の credential helper があるときの警告
#   - setup から走るとき (DOTFILES_SETUP_WARNINGS がある) は、その警告を直し方ごと setup の
#     最後のまとめ用のファイルにも残す
#
# ## 「gh が無い」の作り方
#
# 要るコマンドだけを symlink で並べた PATH で流す。PATH から gh のあるディレクトリを
# 抜く形にしないのは、GitHub の runner の /usr/bin や Nix の profile では gh が
# bash・jq・git と同じディレクトリにあって抜けないため。
#
# 偽の gh の shebang は $BASH から作る。Nix のサンドボックスには /usr/bin/env が無い。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-claude-env.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-claude-env-test.XXXXXX")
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

managed='["commit.gpgsign","tag.gpgsign","url.https://github.com/.insteadOf","credential.https://github.com.helper"]'
base_pairs='[{"k":"commit.gpgsign","v":"false"},{"k":"tag.gpgsign","v":"false"}]'
gh_pairs='[{"k":"url.https://github.com/.insteadOf","v":"git@github.com:"},{"k":"url.https://github.com/.insteadOf","v":"ssh://git@github.com/"},{"k":"credential.https://github.com.helper","v":"!gh auth git-credential"}]'
all_pairs=$(jq -cn --argjson b "${base_pairs}" --argjson g "${gh_pairs}" '$b + $g')
managed_vars='["CLAUDE_CODE_SHELL","CLAUDE_CODE_PLUGIN_PREFER_HTTPS","CLAUDE_CODE_SEND_FEEDBACK","DISABLE_FEEDBACK_COMMAND","DISABLE_AUTOUPDATER","DISABLE_INSTALLATION_CHECKS","FORCE_AUTOUPDATE_PLUGINS","PJP_PR_ASSIGNEE"]'
# Bash tool の shell だけの vars (feedback の送信を止める 2 つを置く前の世代の形)。実行できる bash なら何でもよいので、
# このテストを流している bash を指す
shell_vars=$(jq -cn --arg s "${BASH}" '{CLAUDE_CODE_SHELL: $s}')
# feedback の送信を止める 2 つまでの vars (自動更新を止める 3 つを置く前の世代の形)
feedback_vars=$(jq -cn --argjson v "${shell_vars}" '$v + {CLAUDE_CODE_SEND_FEEDBACK: "0", DISABLE_FEEDBACK_COMMAND: "1"}')
# option によらない vars (自動更新を止める 3 つも足す)
base_vars=$(jq -cn --argjson v "${feedback_vars}" '$v + {DISABLE_AUTOUPDATER: "1", DISABLE_INSTALLATION_CHECKS: "1", FORCE_AUTOUPDATE_PLUGINS: "1"}')
# true のときの vars (plugin の marketplace と plugin を https で取る印を足す)
gh_vars=$(jq -cn --argjson v "${base_vars}" '$v + {CLAUDE_CODE_PLUGIN_PREFER_HTTPS: "1"}')
# $1: gitConfig の組、$2: vars → 状態ファイル
state_of() {
  jq -cn --argjson m "${managed}" --argjson p "$1" --argjson mv "${managed_vars}" --argjson v "$2" \
    '{managed: $m, gitConfig: $p, managedVars: $mv, vars: $v}'
}
state_true=$(state_of "${all_pairs}" "${gh_vars}")
state_false=$(state_of "${base_pairs}" "${base_vars}")
# vars を持たない古い形 (CLAUDE_CODE_SHELL を足す前の世代が置いたもの)
state_old=$(jq -cn --argjson m "${managed}" --argjson p "${all_pairs}" '{managed: $m, gitConfig: $p}')

# 無署名の 2 組だけが入った settings.json の env (gitViaGh より前の形)
env_current='{"GIT_CONFIG_COUNT":"2","GIT_CONFIG_KEY_0":"commit.gpgsign","GIT_CONFIG_VALUE_0":"false","GIT_CONFIG_KEY_1":"tag.gpgsign","GIT_CONFIG_VALUE_1":"false"}'

# 組の配列 → 期待する env (GIT_CONFIG_* だけ)
expect_env() {
  jq -cn --argjson p "$1" '
    {GIT_CONFIG_COUNT: ($p | length | tostring)}
    + ([$p | to_entries[] | {("GIT_CONFIG_KEY_" + (.key | tostring)): .value.k, ("GIT_CONFIG_VALUE_" + (.key | tostring)): .value.v}] | add // {})'
}

# gh だけを持たない PATH。要るコマンドを symlink で並べる。
nogh_bin="${work}/nogh-bin"
mkdir -p "${nogh_bin}"
for c in env jq git awk sed grep tr cat mkdir mktemp mv rm dirname chmod; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${nogh_bin}/${c}"
done

# 1 ケースぶんの HOME を作る。$2: settings.json の中身 (空なら作らない)、$3: 状態ファイル (空なら作らない)
new_home() {
  local h="${work}/$1"
  mkdir -p "${h}/.claude" "${h}/.local/state/dotfiles" "${h}/bin"
  if [[ -n $2 ]]; then printf '%s\n' "$2" >"${h}/.claude/settings.json"; fi
  if [[ -n $3 ]]; then printf '%s\n' "$3" >"${h}/.local/state/dotfiles/claude-env.json"; fi
  # 偽の gh。GH_FAKE_LOGGED_IN=1 なら auth token が成功する
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
if [[ $1 == auth && $2 == token ]]; then
  if [[ ${GH_FAKE_LOGGED_IN:-1} == 1 ]]; then
    echo gho_fake
    exit 0
  fi
  echo "no oauth token found for github.com" >&2
  exit 1
fi
exit 0
EOF
  } >"${h}/bin/gh"
  chmod +x "${h}/bin/gh"
  echo "${h}"
}

# $1: HOME、残り: 足す環境変数。git の global / system の設定は偽の HOME に閉じ込める
run() {
  local h=$1
  shift
  env HOME="${h}" XDG_CONFIG_HOME="${h}/.config" GIT_CONFIG_NOSYSTEM=1 PATH="${h}/bin:${PATH}" "$@" \
    "${BASH}" "${script}" >"${h}/out" 2>"${h}/err"
  echo $? >"${h}/rc"
}

rc() { cat "$1/rc"; }
git_env() { jq -cS '.env // {} | with_entries(select(.key | startswith("GIT_CONFIG_")))' "$1/.claude/settings.json"; }
# settings.json の env の 1 つの値 (無ければ空)
env_value() { jq -r --arg k "$2" '.env[$k] // empty' "$1/.claude/settings.json"; }
same() { [[ $(jq -cS . <<<"$1") == $(jq -cS . <<<"$2") ]]; }

echo "== bootstrap-claude-env.sh: ${script}"

# 1. true: 無署名の 2 組から 5 組になる
h=$(new_home t1 "{\"env\":${env_current}}" "${state_true}")
run "${h}"
if [[ $(rc "${h}") == 0 ]] && same "$(git_env "${h}")" "$(expect_env "${all_pairs}")"; then
  ok "true: 無署名の 2 組に HTTPS の 3 組が足されて 5 組になる"
else
  ng "true: 5 組になる" "rc=$(rc "${h}") got=$(git_env "${h}")"
fi

# 2. 冪等: もう一度流しても変わらない
before=$(jq -cS . "${h}/.claude/settings.json")
run "${h}"
if [[ $(rc "${h}") == 0 && $(jq -cS . "${h}/.claude/settings.json") == "${before}" ]] && grep -q '登録済み' "${h}/out"; then
  ok "true を 2 回流しても変わらない"
else
  ng "true を 2 回流しても変わらない" "rc=$(rc "${h}") out=$(cat "${h}/out")"
fi

# 3. true → false: HTTPS の 3 組が消え、無署名の 2 組だけ残る
printf '%s\n' "${state_false}" >"${h}/.local/state/dotfiles/claude-env.json"
run "${h}"
if [[ $(rc "${h}") == 0 ]] && same "$(git_env "${h}")" "$(expect_env "${base_pairs}")"; then
  ok "true → false で HTTPS の 3 組が消える"
else
  ng "true → false で HTTPS の 3 組が消える" "got=$(git_env "${h}")"
fi

# 4. false → true: また 5 組に戻る
printf '%s\n' "${state_true}" >"${h}/.local/state/dotfiles/claude-env.json"
run "${h}"
if [[ $(rc "${h}") == 0 ]] && same "$(git_env "${h}")" "$(expect_env "${all_pairs}")"; then
  ok "false → true で 5 組に戻る"
else
  ng "false → true で 5 組に戻る" "got=$(git_env "${h}")"
fi

# 5. 管理しない組は順序ごと残り、管理するキーの古い値は捨てられる
init='{"env":{"FOO":"bar","GIT_CONFIG_COUNT":"3","GIT_CONFIG_KEY_0":"core.hooksPath","GIT_CONFIG_VALUE_0":"/x","GIT_CONFIG_KEY_1":"commit.gpgsign","GIT_CONFIG_VALUE_1":"true","GIT_CONFIG_KEY_2":"url.https://github.com/.insteadOf","GIT_CONFIG_VALUE_2":"foo:"},"permissions":{"allow":["x"]}}'
h=$(new_home t5 "${init}" "${state_true}")
run "${h}"
want=$(expect_env "$(jq -cn --argjson p "${all_pairs}" '[{"k":"core.hooksPath","v":"/x"}] + $p')")
if same "$(git_env "${h}")" "${want}"; then
  ok "管理しない組 (core.hooksPath) は先頭に残り、管理キーの古い値は消える"
else
  ng "管理しない組は残り、管理キーの古い値は消える" "got=$(git_env "${h}")"
fi
if [[ $(jq -r '.env.FOO' "${h}/.claude/settings.json") == bar && $(jq -c '.permissions' "${h}/.claude/settings.json") == '{"allow":["x"]}' ]]; then
  ok "env の他のキーと settings の他のキーは残る"
else
  ng "env の他のキーと settings の他のキーは残る" "$(jq -c . "${h}/.claude/settings.json")"
fi

# 6. 状態ファイルが無い: 警告して exit 0、settings.json は変えない
h=$(new_home t6 "{\"env\":${env_current}}" "")
before=$(jq -cS . "${h}/.claude/settings.json")
run "${h}"
if [[ $(rc "${h}") == 0 && $(jq -cS . "${h}/.claude/settings.json") == "${before}" ]] && grep -q 'claude-env.json' "${h}/err"; then
  ok "状態ファイルが無ければ警告して飛ばす (exit 0、変更なし)"
else
  ng "状態ファイルが無ければ警告して飛ばす" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 7. 状態ファイルの形が違う: exit 1、settings.json は変えない
h=$(new_home t7 "{\"env\":${env_current}}" '{"managed":"x"}')
before=$(jq -cS . "${h}/.claude/settings.json")
run "${h}"
if [[ $(rc "${h}") == 1 && $(jq -cS . "${h}/.claude/settings.json") == "${before}" ]]; then
  ok "状態ファイルの形が違えば exit 1 で止まり、変更しない"
else
  ng "状態ファイルの形が違えば exit 1" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 8. settings.json が無い: 作って 5 組を書く
h=$(new_home t8 "" "${state_true}")
run "${h}"
if [[ $(rc "${h}") == 0 ]] && same "$(git_env "${h}")" "$(expect_env "${all_pairs}")"; then
  ok "settings.json が無ければ作って書く"
else
  ng "settings.json が無ければ作って書く" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 9. true で gh が未ログイン: 警告を出す。env は書き、exit 0
h=$(new_home t9 "{\"env\":${env_current}}" "${state_true}")
run "${h}" GH_FAKE_LOGGED_IN=0
if [[ $(rc "${h}") == 0 ]] && same "$(git_env "${h}")" "$(expect_env "${all_pairs}")" \
  && grep -q 'gh auth login' "${h}/err" && grep -q 'gitViaGh' "${h}/err"; then
  ok "true で gh 未ログインなら警告 (gh auth login / gitViaGh を案内)、env は書く"
else
  ng "true で gh 未ログインなら警告" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 10. 登録済みでも gh 未ログインなら警告する
run "${h}" GH_FAKE_LOGGED_IN=0
if [[ $(rc "${h}") == 0 ]] && grep -q 'gh auth login' "${h}/err"; then
  ok "登録済みでも gh 未ログインなら警告する"
else
  ng "登録済みでも gh 未ログインなら警告する" "err=$(cat "${h}/err")"
fi

# 11. true で gh がログイン済み: 警告しない
h=$(new_home t11 "{\"env\":${env_current}}" "${state_true}")
run "${h}" GH_FAKE_LOGGED_IN=1
if [[ $(rc "${h}") == 0 ]] && ! grep -q 'gh auth login' "${h}/err"; then
  ok "true で gh ログイン済みなら警告しない"
else
  ng "true で gh ログイン済みなら警告しない" "err=$(cat "${h}/err")"
fi

# 12. false では gh を見ない (未ログインでも警告しない)
h=$(new_home t12 "{\"env\":${env_current}}" "${state_false}")
run "${h}" GH_FAKE_LOGGED_IN=0
if [[ $(rc "${h}") == 0 ]] && ! grep -q 'gh auth login' "${h}/err"; then
  ok "false なら gh 未ログインでも警告しない"
else
  ng "false なら gh 未ログインでも警告しない" "err=$(cat "${h}/err")"
fi

# 13. true で gh が PATH に無い: 「見つかりません」と出す (「ログインしていません」ではない)
h=$(new_home t13 "{\"env\":${env_current}}" "${state_true}")
env HOME="${h}" XDG_CONFIG_HOME="${h}/.config" GIT_CONFIG_NOSYSTEM=1 PATH="${nogh_bin}" \
  "${BASH}" "${script}" >"${h}/out" 2>"${h}/err"
echo $? >"${h}/rc"
if [[ $(rc "${h}") == 0 ]] && grep -q 'gh が見つかりません' "${h}/err" && ! grep -q 'ログインしていません' "${h}/err"; then
  ok "true で gh が無ければ「見つかりません」と出す"
else
  ng "true で gh が無ければ「見つかりません」と出す" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 14. 未ログインのときは「見つかりません」とは言わない
h=$(new_home t14 "{\"env\":${env_current}}" "${state_true}")
run "${h}" GH_FAKE_LOGGED_IN=0
if grep -q 'ログインしていません' "${h}/err" && ! grep -q '見つかりません' "${h}/err"; then
  ok "未ログインなら「ログインしていません」だけを出す"
else
  ng "未ログインなら「ログインしていません」だけを出す" "err=$(cat "${h}/err")"
fi

# 15. true で git の設定ファイルに別の credential helper がある: 1 行ずつ字下げして警告する
h=$(new_home t15 "{\"env\":${env_current}}" "${state_true}")
printf '[credential]\n\thelper = store\n' >"${h}/.gitconfig"
run "${h}"
if [[ $(rc "${h}") == 0 ]] && grep -q 'credential helper' "${h}/err" \
  && grep -qx '     global credential.helper store' "${h}/err"; then
  ok "true で設定ファイルに別の helper (store) があれば、scope と一緒に警告する"
else
  ng "true で設定ファイルに別の helper があれば警告する" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 16. false なら設定ファイルの helper は見ない
h=$(new_home t16 "{\"env\":${env_current}}" "${state_false}")
printf '[credential]\n\thelper = store\n' >"${h}/.gitconfig"
run "${h}"
if ! grep -q 'credential helper' "${h}/err"; then
  ok "false なら設定ファイルの helper を見ない"
else
  ng "false なら設定ファイルの helper を見ない" "err=$(cat "${h}/err")"
fi

# 17. gh auth setup-git が書く形 (空のリセット + gh) は警告しない
h=$(new_home t17 "{\"env\":${env_current}}" "${state_true}")
printf '[credential "https://github.com"]\n\thelper = \n\thelper = !/nix/store/xxx-gh/bin/gh auth git-credential\n' >"${h}/.gitconfig"
run "${h}"
if ! grep -q 'credential helper' "${h}/err"; then
  ok "gh auth setup-git の形 (空 + gh) は警告しない"
else
  ng "gh auth setup-git の形は警告しない" "err=$(cat "${h}/err")"
fi

# 18. env (command scope) の helper は見ない (Claude のセッションの中から流した場合)
h=$(new_home t18 "{\"env\":${env_current}}" "${state_true}")
run "${h}" GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=credential.helper GIT_CONFIG_VALUE_0=store
if ! grep -q 'credential helper' "${h}/err"; then
  ok "env で渡された helper は設定ファイルの helper として扱わない"
else
  ng "env の helper は扱わない" "err=$(cat "${h}/err")"
fi

# 19. setup から走るとき (DOTFILES_SETUP_WARNINGS がある): gh の警告を、直し方ごと setup の
#     最後のまとめ用のファイルに残す (以前は setup.sh が最後に判定し直していた。TKT-146)
h=$(new_home t19 "{\"env\":${env_current}}" "${state_true}")
run "${h}" GH_FAKE_LOGGED_IN=0 DOTFILES_SETUP_WARNINGS="${h}/warnings"
if [[ $(rc "${h}") == 0 && $(head -n 1 "${h}/warnings" 2>/dev/null) == 'gh にログインしていません。'* ]] \
  && grep -qE '^[[:space:]]+gh auth login' "${h}/warnings"; then
  ok "setup から走るとき、gh の警告を直し方ごとまとめ用に残す"
else
  ng "gh の警告をまとめ用に残す" "rc=$(rc "${h}") warnings=$(cat "${h}/warnings" 2>/dev/null)"
fi

# 20. 設定ファイルの credential helper の警告も、helper の一覧ごと残す
h=$(new_home t20 "{\"env\":${env_current}}" "${state_true}")
printf '[credential]\n\thelper = store\n' >"${h}/.gitconfig"
run "${h}" DOTFILES_SETUP_WARNINGS="${h}/warnings"
if [[ $(rc "${h}") == 0 && $(head -n 1 "${h}/warnings" 2>/dev/null) == *'credential helper があります'* ]] \
  && grep -qx '     global credential.helper store' "${h}/warnings"; then
  ok "setup から走るとき、設定ファイルの helper の警告を一覧ごとまとめ用に残す"
else
  ng "helper の警告をまとめ用に残す" "rc=$(rc "${h}") warnings=$(cat "${h}/warnings" 2>/dev/null)"
fi

# 21. 警告が無ければ、まとめ用には何も残さない
h=$(new_home t21 "{\"env\":${env_current}}" "${state_true}")
run "${h}" GH_FAKE_LOGGED_IN=1 DOTFILES_SETUP_WARNINGS="${h}/warnings"
if [[ $(rc "${h}") == 0 && ! -s ${h}/warnings ]]; then
  ok "警告が無ければ、まとめ用には何も残さない"
else
  ng "警告が無いのにまとめ用に残した" "warnings=$(cat "${h}/warnings" 2>/dev/null)"
fi

# 22. vars の CLAUDE_CODE_SHELL を env に書く (2 回目で変わらないことは 2. が確かめる)
h=$(new_home t22 "{\"env\":${env_current}}" "${state_true}")
run "${h}"
if [[ $(rc "${h}") == 0 && $(env_value "${h}" CLAUDE_CODE_SHELL) == "${BASH}" ]]; then
  ok "vars の CLAUDE_CODE_SHELL を env に書く"
else
  ng "vars の CLAUDE_CODE_SHELL を env に書く" "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json")"
fi

# 23. managedVars の名前の古い値 (zsh) は vars の値で置き換わり、管理しないキーは残る
init=$(jq -cn --argjson e "${env_current}" '{env: ($e + {CLAUDE_CODE_SHELL: "/usr/bin/zsh", FOO: "bar"})}')
h=$(new_home t23 "${init}" "${state_true}")
run "${h}"
if [[ $(rc "${h}") == 0 && $(env_value "${h}" CLAUDE_CODE_SHELL) == "${BASH}" && $(env_value "${h}" FOO) == bar ]]; then
  ok "CLAUDE_CODE_SHELL の古い値 (zsh) は vars の値で置き換わり、管理しないキー (FOO) は残る"
else
  ng "CLAUDE_CODE_SHELL の古い値は vars の値で置き換わる" "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json")"
fi

# 24. managedVars にあって vars に無い名前は env から消す (vars から外したとき)
h=$(new_home t24 "${init}" "$(state_of "${all_pairs}" '{}')")
run "${h}"
if [[ $(rc "${h}") == 0 && -z $(env_value "${h}" CLAUDE_CODE_SHELL) && $(env_value "${h}" FOO) == bar ]]; then
  ok "managedVars にあって vars に無い CLAUDE_CODE_SHELL は env から消え、FOO は残る"
else
  ng "vars に無い CLAUDE_CODE_SHELL は env から消える" "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json")"
fi

# 25. vars を持たない古い状態ファイル (switch 前): GIT_CONFIG_* は書き、手で入れた CLAUDE_CODE_SHELL には
#     触れず、switch を促す。setup から走るときは、まとめにも残す
init=$(jq -cn --argjson e "${env_current}" '{env: ($e + {CLAUDE_CODE_SHELL: "/usr/bin/zsh"})}')
h=$(new_home t25 "${init}" "${state_old}")
run "${h}" DOTFILES_SETUP_WARNINGS="${h}/warnings"
if [[ $(rc "${h}") == 0 ]] && same "$(git_env "${h}")" "$(expect_env "${all_pairs}")" \
  && [[ $(env_value "${h}" CLAUDE_CODE_SHELL) == /usr/bin/zsh ]] \
  && grep -q 'CLAUDE_CODE_SHELL' "${h}/err" && grep -q 'home-manager switch' "${h}/err" \
  && grep -q 'CLAUDE_CODE_SHELL' "${h}/warnings"; then
  ok "古い状態ファイルでは GIT_CONFIG_* だけ書き、CLAUDE_CODE_SHELL に触れずに switch を促す"
else
  ng "古い状態ファイルでは CLAUDE_CODE_SHELL に触れずに switch を促す" \
    "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json") err=$(cat "${h}/err") warnings=$(cat "${h}/warnings" 2>/dev/null)"
fi

# 26. CLAUDE_CODE_SHELL のパスが実行できない: 警告して書く (exit 0)。setup から走るときは、まとめにも残す
#     (警告が出ないときのことは 21. が確かめる)
missing="${work}/no-such-dir/bash"
h=$(new_home t26 "{\"env\":${env_current}}" "$(state_of "${all_pairs}" "$(jq -cn --arg s "${missing}" '{CLAUDE_CODE_SHELL: $s}')")")
run "${h}" DOTFILES_SETUP_WARNINGS="${h}/warnings"
if [[ $(rc "${h}") == 0 && $(env_value "${h}" CLAUDE_CODE_SHELL) == "${missing}" ]] \
  && grep -qF "${missing}" "${h}/err" && grep -qF "${missing}" "${h}/warnings"; then
  ok "CLAUDE_CODE_SHELL のパスが実行できなければ警告し (まとめにも残す)、値は書く"
else
  ng "CLAUDE_CODE_SHELL のパスが実行できなければ警告する" \
    "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json") err=$(cat "${h}/err") warnings=$(cat "${h}/warnings" 2>/dev/null)"
fi

# 27. vars の値が文字列でない: exit 1 で止まり、settings.json は変えない
h=$(new_home t27 "{\"env\":${env_current}}" "$(state_of "${all_pairs}" '{"CLAUDE_CODE_SHELL":1}')")
before=$(jq -cS . "${h}/.claude/settings.json")
run "${h}"
if [[ $(rc "${h}") == 1 && $(jq -cS . "${h}/.claude/settings.json") == "${before}" ]]; then
  ok "vars の値が文字列でなければ exit 1 で止まり、変更しない"
else
  ng "vars の値が文字列でなければ exit 1" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 28. managedVars が名前の配列でない: exit 1 で止まり、settings.json は変えない
h=$(new_home t28 "{\"env\":${env_current}}" "$(jq -cn --argjson s "${state_true}" '$s + {managedVars: "CLAUDE_CODE_SHELL"}')")
before=$(jq -cS . "${h}/.claude/settings.json")
run "${h}"
if [[ $(rc "${h}") == 1 && $(jq -cS . "${h}/.claude/settings.json") == "${before}" ]]; then
  ok "managedVars が名前の配列でなければ exit 1 で止まり、変更しない"
else
  ng "managedVars が名前の配列でなければ exit 1" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 29. true: vars の CLAUDE_CODE_PLUGIN_PREFER_HTTPS を env に "1" で書き、その env を登録したと出す
h=$(new_home t29 "{\"env\":${env_current}}" "${state_true}")
run "${h}"
if [[ $(rc "${h}") == 0 && $(env_value "${h}" CLAUDE_CODE_PLUGIN_PREFER_HTTPS) == 1 ]] \
  && grep -q 'https で取る env (CLAUDE_CODE_PLUGIN_PREFER_HTTPS)' "${h}/out"; then
  ok "true なら CLAUDE_CODE_PLUGIN_PREFER_HTTPS を env に 1 で書き、登録したと出す"
else
  ng "true なら CLAUDE_CODE_PLUGIN_PREFER_HTTPS を env に書く" "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json") out=$(cat "${h}/out")"
fi

# 30. true → false: CLAUDE_CODE_PLUGIN_PREFER_HTTPS は env から消え、CLAUDE_CODE_SHELL と管理しないキー (FOO) は残る。
#     false では登録したとも出さない
init=$(jq -cn --argjson e "${env_current}" '{env: ($e + {FOO: "bar"})}')
h=$(new_home t30 "${init}" "${state_true}")
run "${h}"
printf '%s\n' "${state_false}" >"${h}/.local/state/dotfiles/claude-env.json"
run "${h}"
if [[ $(rc "${h}") == 0 && $(jq -r '.env | has("CLAUDE_CODE_PLUGIN_PREFER_HTTPS")' "${h}/.claude/settings.json") == false ]] \
  && [[ $(env_value "${h}" CLAUDE_CODE_SHELL) == "${BASH}" && $(env_value "${h}" FOO) == bar ]] \
  && ! grep -q 'CLAUDE_CODE_PLUGIN_PREFER_HTTPS' "${h}/out"; then
  ok "true → false で CLAUDE_CODE_PLUGIN_PREFER_HTTPS が env から消え、CLAUDE_CODE_SHELL と FOO は残る"
else
  ng "true → false で CLAUDE_CODE_PLUGIN_PREFER_HTTPS が消える" "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json") out=$(cat "${h}/out")"
fi

# 31. false でも、vars の feedback を止める 2 つ (CLAUDE_CODE_SEND_FEEDBACK=0・DISABLE_FEEDBACK_COMMAND=1) を env に書き、
#     その env を登録したと出す。手で入れた CLAUDE_CODE_SEND_FEEDBACK=1 は 0 に置き換わる
init=$(jq -cn --argjson e "${env_current}" '{env: ($e + {CLAUDE_CODE_SEND_FEEDBACK: "1"})}')
h=$(new_home t31 "${init}" "${state_false}")
run "${h}"
if [[ $(rc "${h}") == 0 && $(env_value "${h}" CLAUDE_CODE_SEND_FEEDBACK) == 0 && $(env_value "${h}" DISABLE_FEEDBACK_COMMAND) == 1 ]] \
  && grep -qF 'feedback の送信を止める env (CLAUDE_CODE_SEND_FEEDBACK・DISABLE_FEEDBACK_COMMAND)' "${h}/out"; then
  ok "false でも feedback を止める 2 つを env に書き (手で入れた 1 は 0 に置き換わる)、登録したと出す"
else
  ng "false でも feedback を止める 2 つを env に書く" "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json") out=$(cat "${h}/out")"
fi

# 32. vars に feedback を止める 2 つが無い (それを置く前の世代の状態ファイル) なら、その env を登録したとは出さない
h=$(new_home t32 "{\"env\":${env_current}}" "$(state_of "${base_pairs}" "${shell_vars}")")
run "${h}"
if [[ $(rc "${h}") == 0 ]] && ! grep -qF 'feedback の送信を止める env' "${h}/out"; then
  ok "vars に feedback を止める 2 つが無ければ、登録したとは出さない"
else
  ng "vars に feedback を止める 2 つが無ければ、登録したとは出さない" "rc=$(rc "${h}") out=$(cat "${h}/out")"
fi

# 34. false でも、vars の自動更新を止める 3 つ (DISABLE_AUTOUPDATER・DISABLE_INSTALLATION_CHECKS・FORCE_AUTOUPDATE_PLUGINS) を env に書き、
#     その env を登録したと出し、claude doctor で確かめる 1 行を出す。手で入れた DISABLE_AUTOUPDATER=0 は 1 に置き換わる
init=$(jq -cn --argjson e "${env_current}" '{env: ($e + {DISABLE_AUTOUPDATER: "0"})}')
h=$(new_home t34 "${init}" "${state_false}")
run "${h}"
if [[ $(rc "${h}") == 0 && $(env_value "${h}" DISABLE_AUTOUPDATER) == 1 && $(env_value "${h}" DISABLE_INSTALLATION_CHECKS) == 1 ]] \
  && [[ $(env_value "${h}" FORCE_AUTOUPDATE_PLUGINS) == 1 ]] \
  && grep -qF '自動更新を止める env (DISABLE_AUTOUPDATER・DISABLE_INSTALLATION_CHECKS・FORCE_AUTOUPDATE_PLUGINS)' "${h}/out" \
  && grep -qF 'claude doctor を打つ (Auto-updates: disabled' "${h}/out"; then
  ok "false でも自動更新を止める 3 つを env に書き (手で入れた 0 は 1 に置き換わる)、登録したと出す"
else
  ng "false でも自動更新を止める 3 つを env に書く" "rc=$(rc "${h}") env=$(jq -c '.env' "${h}/.claude/settings.json") out=$(cat "${h}/out")"
fi

# 35. vars に自動更新を止める 3 つが無い (それを置く前の世代の状態ファイル) なら、その env を登録したとは出さない
h=$(new_home t35 "{\"env\":${env_current}}" "$(state_of "${base_pairs}" "${feedback_vars}")")
run "${h}"
if [[ $(rc "${h}") == 0 ]] && ! grep -qF '自動更新を止める env' "${h}/out" && ! grep -qF 'claude doctor' "${h}/out"; then
  ok "vars に自動更新を止める 3 つが無ければ、登録したとは出さない"
else
  ng "vars に自動更新を止める 3 つが無ければ、登録したとは出さない" "rc=$(rc "${h}") out=$(cat "${h}/out")"
fi

# 33. PJP_PR_ASSIGNEE が vars にあれば env に書き、外したら env から消える
pr_vars=$(jq -cn --argjson v "${gh_vars}" '$v + {PJP_PR_ASSIGNEE: "alice"}')
h=$(new_home t33 "{\"env\":${env_current}}" "$(state_of "${all_pairs}" "${pr_vars}")")
run "${h}"
r1=$(env_value "${h}" PJP_PR_ASSIGNEE)
out1=$(cat "${h}/out")
printf '%s\n' "${state_true}" >"${h}/.local/state/dotfiles/claude-env.json"
run "${h}"
has_after=$(jq -r '.env | has("PJP_PR_ASSIGNEE")' "${h}/.claude/settings.json")
if [[ ${r1} == alice && ${out1} == *"PJP_PR_ASSIGNEE"* && ${has_after} == false ]]; then
  ok "PJP_PR_ASSIGNEE は vars にあれば env に書き、外せば env から消える"
else
  ng "PJP_PR_ASSIGNEE の追加と削除" "r1=${r1} has_after=${has_after} out1=${out1}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
