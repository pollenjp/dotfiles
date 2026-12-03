#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code のモデルごとの値 (modelSettings。今は auto-compact の窓 autoCompactWindow) を ~/.claude/settings.json へ登録する。
# 冪等。`setup.sh --update` でも毎回走る。
#
# tool: claude (dotfiles.claude.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。~/.local/state/dotfiles/group.json の
#   tools でこの道具が off のホスト (グループ minimum でこの道具を足していないホストなど) では、setup はこの手順を飛ばす。
#
# ## 何のために
#
# auto-compact の窓を 1M tokens に固定する。Claude Code は Opus 5.5 などの 1M のモデルで、auto (設定なし) の窓の既定を
# 400k に下げ始めた (起動時に「Autocompact now defaults to 400k tokens」の選択を出し、答えずに閉じると auto のまま 400k で
# compact する)。settings.json に `modelSettings.<モデル>.autoCompactWindow` の数を書くと、それが auto の既定より先に効く。
# 選択の「Keep 1M」も `/autocompact 1m` も同じキーに同じ値を書く。どのホスト・どのアカウントでも同じにするため、ここで書く。
#
# 先に書いておいても、その選択は (アカウントごとに 1 回) 出る。答えずに閉じても、ここで書いた 1M のまま変わらない。
# 「Apply」を選ぶとこのキーが下がるので、次の setup で 1M に戻る。調べた経緯は nix/README.md の
# 「auto-compact の窓を 1M に固定する」。
#
# ## 何を読むか
#
# home-manager が置く ~/.local/state/dotfiles/claude-model-settings.json (中身は nix/files/claude/model-settings.json。
# `{<モデル>: {<キー>: <値>, ...}, ...}`)。Windows の runner の手順 claude-model-settings も同じファイルを repo から読む。
#
# 無ければ、この形を置く世代へまだ switch していないということなので、
# 警告して exit 0 する (setup.sh は手順が 1 つ失敗すると残りを走らせないため)。
#
# ## 何をするか
#
# ~/.claude/settings.json の .modelSettings.<モデル>.<キー> に、生成ファイルの値を書く。
#
#   - 生成ファイルにあるモデル・キーだけを書く。同じモデルのほかのキー (Claude Code が書く値) と、ほかのモデルは残す
#   - 生成ファイルから外したキーは消さない (そのまま残る。戻すなら /autocompact auto)
#   - 他のキーは保持する。同じ内容なら何もしない
#   - 書いたキーは、元の値 (無ければ「(無し)」) と書いた値を並べて出す
#
# ~/.claude-<名前>/settings.json は ~/.claude/settings.json への symlink なので (bootstrap-claude-accounts.sh)、
# claude-<名前> のアカウントにも同じ値が効く。
#
# ## なぜ Nix でやらないのか
#
# settings.json は Claude Code 自身が書き換える (権限の「常に許可」・/autocompact など) ため、
# store 上の read-only ファイルにできない。bootstrap-claude-footer-links.sh とまったく同じ切り分け。

set -eu -o pipefail

settings="${HOME}/.claude/settings.json"
generated="${HOME}/.local/state/dotfiles/claude-model-settings.json"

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

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

if [[ ! -r ${generated} ]]; then
  warn "生成ファイルがありません: ${generated}" \
    "model-settings.json を置く世代へ先に home-manager switch してください。" \
    "この手順は飛ばします。"
  exit 0
fi

if ! jq -e 'type == "object" and all(.[]; type == "object")' "${generated}" >/dev/null 2>&1; then
  echo "${generated} が {<モデル>: {<キー>: <値>, ...}, ...} の形ではありません。" >&2
  exit 1
fi

mkdir -p "$(dirname "${settings}")"
[[ -f ${settings} ]] || echo '{}' >"${settings}"

if ! jq -e . "${settings}" >/dev/null 2>&1; then
  echo "${settings} が JSON として壊れています。手で直してください。" >&2
  exit 1
fi

# 書く先が object でなければ、上書きで手の値を消さないよう止める。
if ! jq -e --slurpfile gen "${generated}" '
  (.modelSettings // {}) as $cur
  | ($cur | type == "object")
  and all($gen[0] | keys[]; ($cur[.] // {}) | type == "object")
' "${settings}" >/dev/null; then
  echo "${settings} の modelSettings (か、その中のモデルの値) が map (JSON object) ではありません。手で直してください。" >&2
  exit 1
fi

# 書く値と違う (か無い) キーの行 (`  <モデル>.<キー>: <今の値> -> <書く値>`)。無ければ空。
changes=$(jq -r --slurpfile gen "${generated}" '
  (.modelSettings // {}) as $cur
  | $gen[0] | to_entries[] | .key as $m | ($cur[$m] // {}) as $c
  | .value | to_entries[] | .key as $k | .value as $v
  | select(($c | has($k) | not) or $c[$k] != $v)
  | "  \($m).\($k): \(if $c | has($k) then ($c[$k] | tojson) else "(無し)" end) -> \($v | tojson)"
' "${settings}")

if [[ -z ${changes} ]]; then
  echo "登録済みです: ${settings} の .modelSettings ($(jq -r 'keys | join(", ")' "${generated}"))"
  exit 0
fi

tmp=$(mktemp "${settings}.XXXXXX")
# jq が落ちたときに settings.json の隣へ中間ファイルを残さない。
trap 'rm -f "${tmp}"' EXIT

jq --slurpfile gen "${generated}" '
  .modelSettings = reduce ($gen[0] | to_entries[]) as $e
    (.modelSettings // {}; .[$e.key] = ((.[$e.key] // {}) + $e.value))
' "${settings}" >"${tmp}"
mv "${tmp}" "${settings}"

echo "登録しました: ${settings} の modelSettings"
printf '%s\n' "${changes}"
echo
echo "新しい Claude Code の会話から効きます (実行中の会話は /autocompact で今の値を確かめる)。"
