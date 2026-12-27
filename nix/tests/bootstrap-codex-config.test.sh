#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-codex-config.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-codex-config.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - ~/.codex/config.toml が無いときに新規作成し project_doc_fallback_filenames・[tui.keymap.composer]・[projects."<worker>"] (trust_level = "trusted") を書く
#   - 既に期待値と同じときは変更せず退避ファイルも作らない (冪等)
#   - 既存の他キー・テーブル・コメントを保持して project_doc_fallback_filenames・[tui.keymap.composer]・[projects."<worker>"] を追加・更新し、退避ファイルを作る
#   - 複数行配列の project_doc_fallback_filenames を期待値へ更新し他キーを保持する
#   - 既存の [tui.keymap.composer] セクションがある場合、他キーとコメントを保持しつつ queue / submit のみを追加・更新する
#   - 既存の [projects."<worker>"] セクションがある場合、他キー・コメント・他プロジェクト・CRLF を保持しつつ trust_level = "trusted" のみ追加・更新する
#   - 既存の [tui] や [tui.keymap] がある場合でも [tui.keymap.composer] を衝突なく追記できる
#   - 前の値 (queue = "enter" / submit = "ctrl-enter"、submit = ["enter", "ctrl-enter"]) の config.toml を、他キーとコメントを保持して新しい値へ書き換える
#   - XDG_STATE_HOME が絶対パスならそちら、相対パスなら既定 (~/.local/state/pjp/mq/worker) を trust する
#   - 壊れた TOML やインラインテーブル等で定義済みの tui.keymap.composer / projects.<worker> は上書きせずエラー終了する

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-codex-config.sh}

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-codex-config-test.XXXXXX")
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

# 1. 新規作成
h1="${work}/h1"
mkdir -p "${h1}"
env -u XDG_STATE_HOME HOME="${h1}" bash "${script}" >/dev/null 2>&1
rc=$?
want_w1="${h1}/.local/state/pjp/mq/worker"
if [[ ${rc} == 0 ]] \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d == {"project_doc_fallback_filenames": ["CLAUDE.md"], "tui": {"keymap": {"composer": {"queue": "tab", "submit": "enter"}}}, "projects": {sys.argv[2]: {"trust_level": "trusted"}}}' "${h1}/.codex/config.toml" "${want_w1}"; then
  ok "config.toml が無いときに新規作成する"
else
  ng "新規作成" "rc=${rc} body=$(cat "${h1}/.codex/config.toml" 2>&1)"
fi

# 2. 冪等性 (退避ファイルを作らない)
env -u XDG_STATE_HOME HOME="${h1}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt=$(find "${h1}/.codex" -name 'config.toml.bak.*' | wc -l)
if [[ ${rc} == 0 && ${bak_cnt} == 0 ]]; then
  ok "既に設定済みなら無変更で退避ファイルも作らない"
else
  ng "冪等性" "rc=${rc} bak=${bak_cnt}"
fi

# 3. 既存の他キー・コメント・テーブルを保持して追記 + 退避
h2="${work}/h2"
mkdir -p "${h2}/.codex"
cat >"${h2}/.codex/config.toml" <<'EOF'
# ユーザー設定コメント
model = "gpt-5"

[mcp_servers.demo]
command = "demo"
EOF
env -u XDG_STATE_HOME HOME="${h2}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt=$(find "${h2}/.codex" -name 'config.toml.bak.*' | wc -l)
want_w2="${h2}/.local/state/pjp/mq/worker"
if [[ ${rc} == 0 && ${bak_cnt} == 1 ]] \
  && grep -qF '# ユーザー設定コメント' "${h2}/.codex/config.toml" \
  && grep -qF 'model = "gpt-5"' "${h2}/.codex/config.toml" \
  && grep -qF '[mcp_servers.demo]' "${h2}/.codex/config.toml" \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["project_doc_fallback_filenames"] == ["CLAUDE.md"] and d["model"] == "gpt-5" and d["mcp_servers"]["demo"]["command"] == "demo" and d["tui"]["keymap"]["composer"] == {"queue": "tab", "submit": "enter"} and d["projects"][sys.argv[2]] == {"trust_level": "trusted"}' "${h2}/.codex/config.toml" "${want_w2}"; then
  ok "既存キー・コメント・テーブルを保持して追記し退避ファイルを作る"
else
  ng "追記と保持" "rc=${rc} bak=${bak_cnt} body=$(cat "${h2}/.codex/config.toml")"
fi

# 4. 複数行配列の既存キーを更新
h3="${work}/h3"
mkdir -p "${h3}/.codex"
cat >"${h3}/.codex/config.toml" <<'EOF'
project_doc_fallback_filenames = [
  "OLD.md",
]
model = "o3"
EOF
HOME="${h3}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 ]] \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["project_doc_fallback_filenames"] == ["CLAUDE.md"] and d["model"] == "o3" and d["tui"]["keymap"]["composer"] == {"queue": "tab", "submit": "enter"}' "${h3}/.codex/config.toml"; then
  ok "既存の複数行配列を期待値へ更新し他キーを保持する"
else
  ng "複数行配列更新" "rc=${rc} body=$(cat "${h3}/.codex/config.toml")"
fi

# 5. 既存の [tui.keymap.composer] セクションの他キー・コメントを保持しつつ queue/submit のみ更新・追加
h5="${work}/h5"
mkdir -p "${h5}/.codex"
cat >"${h5}/.codex/config.toml" <<'EOF'
project_doc_fallback_filenames = ["CLAUDE.md"]

[tui.keymap.composer] # ユーザーコメント
# composer 内のコメント
other_action = "ctrl-x"
queue = "ctrl-q"

[mcp_servers.demo]
command = "demo"
EOF
HOME="${h5}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt=$(find "${h5}/.codex" -name 'config.toml.bak.*' | wc -l)
if [[ ${rc} == 0 && ${bak_cnt} == 1 ]] \
  && grep -qF '# composer 内のコメント' "${h5}/.codex/config.toml" \
  && grep -qF 'other_action = "ctrl-x"' "${h5}/.codex/config.toml" \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["tui"]["keymap"]["composer"] == {"other_action": "ctrl-x", "queue": "tab", "submit": "enter"} and d["mcp_servers"]["demo"]["command"] == "demo"' "${h5}/.codex/config.toml"; then
  ok "既存の [tui.keymap.composer] の他キーとコメントを保持して queue/submit を更新・追加する"
else
  ng "既存 composer 更新" "rc=${rc} bak=${bak_cnt} body=$(cat "${h5}/.codex/config.toml")"
fi

# 2 回目で冪等
HOME="${h5}" bash "${script}" >/dev/null 2>&1
bak_cnt2=$(find "${h5}/.codex" -name 'config.toml.bak.*' | wc -l)
if [[ ${bak_cnt2} == 1 ]]; then
  ok "既存 composer 更新後の 2 回目は冪等で退避が増えない"
else
  ng "既存 composer 冪等性" "bak_cnt2=${bak_cnt2}"
fi

# 6. 既存の [tui]・[tui.keymap] がある場合でも [tui.keymap.composer] を追記できる
h6="${work}/h6"
mkdir -p "${h6}/.codex"
cat >"${h6}/.codex/config.toml" <<'EOF'
project_doc_fallback_filenames = ["CLAUDE.md"]

[tui]
notifications = true

[tui.keymap.editor]
insert_newline = "ctrl-j"
EOF
HOME="${h6}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 ]] \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["tui"]["notifications"] is True and d["tui"]["keymap"]["editor"]["insert_newline"] == "ctrl-j" and d["tui"]["keymap"]["composer"] == {"queue": "tab", "submit": "enter"}' "${h6}/.codex/config.toml"; then
  ok "既存の [tui] と [tui.keymap.editor] を保持して [tui.keymap.composer] を追記する"
else
  ng "既存 tui 保持" "rc=${rc} body=$(cat "${h6}/.codex/config.toml")"
fi

# 6b. 前の値 (queue = "enter" / submit = "ctrl-enter") から新しい値へ書き換える
h8="${work}/h8"
mkdir -p "${h8}/.codex"
cat >"${h8}/.codex/config.toml" <<'EOF2'
project_doc_fallback_filenames = ["CLAUDE.md"]
model = "gpt-5"

[tui.keymap.composer]
# 前の dotfiles が書いた値
queue = "enter"
submit = "ctrl-enter"

[mcp_servers.demo]
command = "demo"
EOF2
HOME="${h8}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt=$(find "${h8}/.codex" -name 'config.toml.bak.*' | wc -l)
if [[ ${rc} == 0 && ${bak_cnt} == 1 ]] \
  && grep -qF '# 前の dotfiles が書いた値' "${h8}/.codex/config.toml" \
  && grep -qxF 'queue = "tab"' "${h8}/.codex/config.toml" \
  && grep -qxF 'submit = "enter"' "${h8}/.codex/config.toml" \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["tui"]["keymap"]["composer"] == {"queue": "tab", "submit": "enter"} and d["model"] == "gpt-5" and d["mcp_servers"]["demo"]["command"] == "demo"' "${h8}/.codex/config.toml"; then
  ok "前の値 (queue = enter / submit = ctrl-enter) を他キーとコメントを保持して新しい値へ書き換える"
else
  ng "前の値からの書き換え" "rc=${rc} bak=${bak_cnt} body=$(cat "${h8}/.codex/config.toml")"
fi

# 書き換えた後の 2 回目は冪等
HOME="${h8}" bash "${script}" >/dev/null 2>&1
bak_cnt2=$(find "${h8}/.codex" -name 'config.toml.bak.*' | wc -l)
if [[ ${bak_cnt2} == 1 ]]; then
  ok "前の値からの書き換え後の 2 回目は冪等で退避が増えない"
else
  ng "前の値からの書き換えの冪等性" "bak_cnt2=${bak_cnt2}"
fi

# 6c. 1 つ前の値 (submit = ["enter", "ctrl-enter"]) から submit = "enter" へ書き換える
h9="${work}/h9"
mkdir -p "${h9}/.codex"
cat >"${h9}/.codex/config.toml" <<'EOF2'
project_doc_fallback_filenames = ["CLAUDE.md"]

[tui.keymap.composer]
queue = "tab"
submit = [
  "enter",
  "ctrl-enter",
]
other_action = "ctrl-x"
EOF2
HOME="${h9}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 ]] \
  && grep -qxF 'submit = "enter"' "${h9}/.codex/config.toml" \
  && ! grep -qF 'ctrl-enter' "${h9}/.codex/config.toml" \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["tui"]["keymap"]["composer"] == {"queue": "tab", "submit": "enter", "other_action": "ctrl-x"}' "${h9}/.codex/config.toml"; then
  ok "1 つ前の値 (submit = [enter, ctrl-enter]) を submit = enter へ書き換え、他キーを残す"
else
  ng "1 つ前の値からの書き換え" "rc=${rc} body=$(cat "${h9}/.codex/config.toml")"
fi

# 7. 壊れた TOML は上書きせず exit 1
h4="${work}/h4"
mkdir -p "${h4}/.codex"
printf 'model = [\n' >"${h4}/.codex/config.toml"
HOME="${h4}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} != 0 && $(cat "${h4}/.codex/config.toml") == 'model = [' ]]; then
  ok "壊れた TOML は上書きせずエラー終了する"
else
  ng "壊れた TOML" "rc=${rc} body=$(cat "${h4}/.codex/config.toml")"
fi

# 8. インラインテーブルで既に定義された tui.keymap.composer (異なる値) は上書きせずエラー終了する
h7="${work}/h7"
mkdir -p "${h7}/.codex"
cat >"${h7}/.codex/config.toml" <<'EOF'
project_doc_fallback_filenames = ["CLAUDE.md"]

[tui.keymap]
composer = { queue = "enter", submit = "ctrl-enter" }
EOF
before_h7=$(cat "${h7}/.codex/config.toml")
env -u XDG_STATE_HOME HOME="${h7}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} != 0 && $(cat "${h7}/.codex/config.toml") == "${before_h7}" ]]; then
  ok "インラインテーブルで別値が定義済みの tui.keymap.composer は上書きせずエラー終了する"
else
  ng "インラインテーブル衝突" "rc=${rc} body=$(cat "${h7}/.codex/config.toml")"
fi

# 9. 既存 [projects."<worker>"] の他キー・コメント・他プロジェクト・CRLF を保持しつつ trust_level を更新し、2 回目は冪等
h10="${work}/h10"
mkdir -p "${h10}/.codex"
want_w10="${h10}/.local/state/pjp/mq/worker"
printf 'project_doc_fallback_filenames = ["CLAUDE.md"]\r\n\r\n[tui.keymap.composer]\r\nqueue = "tab"\r\nsubmit = "enter"\r\n\r\n[projects."/home/example/other"]\r\ntrust_level = "trusted"\r\n\r\n[projects."%s"] # project comment\r\n# keep comment\r\nsandbox_mode = "workspace-write"\r\ntrust_level = "untrusted"\r\n' "${want_w10}" >"${h10}/.codex/config.toml"
env -u XDG_STATE_HOME HOME="${h10}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt10=$(find "${h10}/.codex" -name 'config.toml.bak.*' | wc -l)
if [[ ${rc} == 0 && ${bak_cnt10} == 1 ]] \
  && grep -qF '# keep comment' "${h10}/.codex/config.toml" \
  && python3 -c 'import tomllib, sys; raw = open(sys.argv[1], "rb").read(); assert b"\r\n" in raw; d = tomllib.loads(raw.decode()); assert d["projects"]["/home/example/other"] == {"trust_level": "trusted"} and d["projects"][sys.argv[2]] == {"sandbox_mode": "workspace-write", "trust_level": "trusted"}' "${h10}/.codex/config.toml" "${want_w10}"; then
  ok "既存 [projects.<worker>] の他キー・コメント・他プロジェクト・CRLF を保持して trust_level を更新する"
else
  ng "既存 projects 更新" "rc=${rc} bak=${bak_cnt10} body=$(cat "${h10}/.codex/config.toml")"
fi
env -u XDG_STATE_HOME HOME="${h10}" bash "${script}" >/dev/null 2>&1
bak_cnt10_2=$(find "${h10}/.codex" -name 'config.toml.bak.*' | wc -l)
if [[ ${bak_cnt10_2} == 1 ]]; then
  ok "既存 projects 更新後の 2 回目は冪等で退避が増えない"
else
  ng "既存 projects 冪等性" "bak_cnt10_2=${bak_cnt10_2}"
fi

# 10. インラインテーブルで別値定義済みの projects.<worker> は上書きせずエラー終了する
h11="${work}/h11"
mkdir -p "${h11}/.codex"
want_w11="${h11}/.local/state/pjp/mq/worker"
cat >"${h11}/.codex/config.toml" <<EOF
project_doc_fallback_filenames = ["CLAUDE.md"]

[tui.keymap.composer]
queue = "tab"
submit = "enter"

[projects]
"${want_w11}" = { trust_level = "untrusted" }
EOF
before_h11=$(cat "${h11}/.codex/config.toml")
env -u XDG_STATE_HOME HOME="${h11}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} != 0 && $(cat "${h11}/.codex/config.toml") == "${before_h11}" ]]; then
  ok "インラインテーブルで別値定義済みの projects.<worker> は上書きせずエラー終了する"
else
  ng "projects インライン衝突" "rc=${rc} body=$(cat "${h11}/.codex/config.toml")"
fi

# 11. XDG_STATE_HOME (絶対パス・相対パスフォールバック)
h12="${work}/h12"
mkdir -p "${h12}"
custom_state="${work}/xdg-state-h12"
env HOME="${h12}" XDG_STATE_HOME="${custom_state}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 ]] \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["projects"][sys.argv[2]] == {"trust_level": "trusted"}' "${h12}/.codex/config.toml" "${custom_state}/pjp/mq/worker"; then
  ok "XDG_STATE_HOME が絶対パスのときは <XDG_STATE_HOME>/pjp/mq/worker を登録する"
else
  ng "XDG_STATE_HOME 絶対パス" "rc=${rc} body=$(cat "${h12}/.codex/config.toml" 2>&1)"
fi
env HOME="${h12}" XDG_STATE_HOME="rel/state" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 ]] \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["projects"][sys.argv[2]] == {"trust_level": "trusted"} and d["projects"][sys.argv[3]] == {"trust_level": "trusted"}' "${h12}/.codex/config.toml" "${custom_state}/pjp/mq/worker" "${h12}/.local/state/pjp/mq/worker"; then
  ok "XDG_STATE_HOME が相対パスのときは既定 ~/.local/state/pjp/mq/worker へフォールバックする"
else
  ng "XDG_STATE_HOME 相対パス" "rc=${rc} body=$(cat "${h12}/.codex/config.toml" 2>&1)"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
