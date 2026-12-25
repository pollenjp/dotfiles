#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の公式プラグインを導入する。
# 冪等。`setup.sh --update` でも毎回走る。
#
# order: 20
#
# ^ setup.sh が読む実行順。claude を入れる bootstrap-mise.sh (order: 10) の
#   後、かつ他の bootstrap-* (既定の 50) より前に走らせる。
#   仕組みは nix/README.md 「bootstrap の実行順」。
#
# tool: claude (dotfiles.claude.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。~/.local/state/dotfiles/group.json の
#   tools でこの道具が off のホスト (グループ minimum でこの道具を足していないホストなど) では、setup はこの手順を飛ばす。
#
# ## なぜ Nix でやらないのか
#
# プラグインの実体は ~/.claude/plugins/ 以下へ clone され、有効/無効は
# settings.json の enabledPlugins に載る。どちらも Claude Code 自身が
# 書き換えるので store 管理下に置けない。bootstrap-claude-hook.sh と同じ切り分け。
#
# ## なぜ jq で settings.json を書かないのか
#
# 他の bootstrap-claude-*.sh は jq でキーを刺しているが、プラグインだけは
# それでは足りない。enabledPlugins は「既に入っているものを有効にする」
# フラグでしかなく、書いても**実体は取得されない**。使い捨ての
# CLAUDE_CONFIG_DIR に enabledPlugins だけを書いて実セッションを起動し、
# installed_plugins.json が {} のままであることを確認済み。
#
# marketplace の登録も別途要る。公式 marketplace すら事前登録されていない。
# どちらも CLI が settings.json へ書く (extraKnownMarketplaces / enabledPlugins)
# ので、ここで jq を触る必要はない。
#
# ## 何をするか
#
#   1. 公式 marketplace (anthropics/claude-plugins-official) を登録する
#   2. 下の plugins を install する (enabledPlugins も CLI が立てる)。入れられない plugin があっても
#      警告して残りを入れ、exit 0 する (setup.sh は手順が 1 つ失敗すると残りを走らせないため)
#
# 冪等。既に在れば「already installed」と出て exit 0 する。
# 版は上げない (plugin update は呼ばない)。「先端は取らない」方針に合わせ、
# 導入済みのものはそのままにする。

set -eu -o pipefail

# 入れる先は ~/.claude。claude-personal / claude-work のセッションの中から setup を流すと
# CLAUDE_CONFIG_DIR が引き継がれ、そちらの dir へ入ってしまうので外す。
# (~/.claude を指定するのも不可。.claude.json の置き場所まで変わる)
unset CLAUDE_CONFIG_DIR

marketplace_repo="anthropics/claude-plugins-official"
marketplace="claude-plugins-official"

plugins=(
  superpowers
  frontend-design
  playwright
  # 前提の python3 (3.9 以上) は home/modules/python.nix が入れる。Pro のアカウントは dynamic workflows を
  # /config で on にする (nix/README.md「2.1 Claude Code の公式プラグイン」)
  claude-security
)

# 手順を止めない警告を出す。引数は 1 つが 1 行で、2 つ目からは字下げした続きの行になる。
# setup.sh から走るときは、最後の「警告のまとめ」にも同じ行を残す (summary_warn)。
warn() {
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  printf '!! %s\n' "${text//${nl}/${nl}   }" >&2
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

# claude の探し方。
#
# claude は home-manager が nix/pkgs/claude-code で profile に入れる (前は bootstrap-mise.sh が mise で入れていた)。setup は
# switch の後にこの手順を流すが、素の login の env で流すと profile の bin が PATH に無いことがあるので、PATH に無ければ
# profile の置き場所を直に見る。
# 素の claude の wrapper (dotfiles.claude.tokens.default のホストの ~/.local/share/claude-account/bin/claude。素の claude を token で
# 起こす。home/modules/claude.nix) は飛ばす。plugin の出し入れに token は要らず、token がまだ無いと wrapper は claude を起こさずに止まる。
# wrapper は claude-account の script への link なので、PATH の綴りによらず、辿った先が …/bin/claude-account なら飛ばす (readlink -f の
# 無い古い macOS では、置き場のパスとの一致だけを見る)。
# mise の shim (mise の実行ファイルへの symlink。辿った先の名前が mise) も飛ばす。mise に claude の版が残っている (前の setup が mise で
# 入れた claude) と、対話のシェルの PATH では shim が profile より前に来る。shim は、版の決まらない claude を PATH の shim の置き場の
# 外の最初の claude へ渡すので、shim を選ぶと、上で飛ばしたはずの wrapper に渡る (readlink -f の無い古い macOS では見分けられず、
# shim を選ぶ)
claude=""
bare_wrapper="${HOME}/.local/share/claude-account/bin/claude"
while IFS= read -r c; do
  [[ -n ${c} && ${c} != "${bare_wrapper}" ]] || continue
  real=$(readlink -f -- "${c}" 2>/dev/null) || real=""
  if [[ ${real} == */bin/claude-account || ${real##*/} == mise ]]; then
    continue
  fi
  claude=${c}
  break
done < <(type -ap claude 2>/dev/null || true)
# PATH に無ければ (素の login の env で流したなど)、home-manager の profile の claude (nix/pkgs/claude-code) を探す
if [[ -z ${claude} ]]; then
  for c in "${HOME}/.nix-profile/bin/claude" "${HOME}/.local/state/nix/profiles/profile/bin/claude"; do
    if [[ -x ${c} ]]; then
      claude=${c}
      break
    fi
  done
fi

# 見つからないときに exit 1 しないのは、setup.sh が手順を 1 つ失敗させると
# 残りを走らせないため。ここで落とすと後続の bootstrap が巻き添えになる。
# bootstrap-claude-skills.sh が鍵の無いマシンで exit 0 しているのと同じ扱い。
if [[ -z ${claude} || ! -x ${claude} ]]; then
  warn "claude が見つかりません。プラグインの導入は飛ばします。" \
    "先に home-manager switch (~/dotfiles/setup --update) で claude (nix/pkgs/claude-code) を入れてから" \
    "  ~/dotfiles/setup --steps bootstrap-claude-plugins" \
    "で入れ直してください。"
  exit 0
fi

echo "==> marketplace: ${marketplace_repo}"

# clone は SSH (git@github.com:) で行われる。public な repo だが Claude Code
# 側の既定がそうなっているので、GitHub の鍵が無いマシンでは失敗する。
# これも「環境がまだ整っていない」側の失敗なので exit 0 で流す。
if ! "${claude}" plugin marketplace add "${marketplace_repo}"; then
  echo >&2
  warn "marketplace の登録に失敗しました。プラグインの導入は飛ばします。" \
    "clone は SSH (git@github.com:) で行われるので、GitHub の鍵が要ります。"
  exit 0
fi

echo
echo "==> plugins"
for p in "${plugins[@]}"; do
  # 手元の marketplace の一覧が古いと、足したばかりの plugin は「not found in marketplace」で入らない。
  # 入れ直し方を添えて、残りの plugin と後続の手順へ進む
  if ! "${claude}" plugin install "${p}@${marketplace}" -y; then
    warn "plugin を入れられませんでした: ${p}@${marketplace}" \
      "「not found in marketplace」なら手元の一覧が古いので、" \
      "  claude plugin marketplace update ${marketplace}" \
      "で新しくしてから ~/dotfiles/setup --steps bootstrap-claude-plugins で入れ直してください。"
  fi
done

echo
echo "--- claude plugin list ---"
"${claude}" plugin list
echo
echo "Claude Code を再起動すると有効になります。"
