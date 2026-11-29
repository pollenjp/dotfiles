#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-codex-config.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-codex-config.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - ~/.codex/config.toml が無いときに新規作成し project_doc_fallback_filenames = ["CLAUDE.md"] を書く
#   - 既存の他キー・テーブル・コメントを保持して project_doc_fallback_filenames を追加・更新し、退避ファイルを作る
#   - 既に期待値と同じときは変更せず退避ファイルも作らない (冪等)
#   - TOML が壊れているときは上書きせずエラー終了する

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
HOME="${h1}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 && $(cat "${h1}/.codex/config.toml") == 'project_doc_fallback_filenames = ["CLAUDE.md"]' ]]; then
  ok "config.toml が無いときに新規作成する"
else
  ng "新規作成" "rc=${rc} body=$(cat "${h1}/.codex/config.toml" 2>&1)"
fi

# 2. 冪等性 (退避ファイルを作らない)
HOME="${h1}" bash "${script}" >/dev/null 2>&1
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
HOME="${h2}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt=$(find "${h2}/.codex" -name 'config.toml.bak.*' | wc -l)
if [[ ${rc} == 0 && ${bak_cnt} == 1 ]] \
  && grep -qF '# ユーザー設定コメント' "${h2}/.codex/config.toml" \
  && grep -qF 'model = "gpt-5"' "${h2}/.codex/config.toml" \
  && grep -qF '[mcp_servers.demo]' "${h2}/.codex/config.toml" \
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["project_doc_fallback_filenames"] == ["CLAUDE.md"] and d["model"] == "gpt-5" and d["mcp_servers"]["demo"]["command"] == "demo"' "${h2}/.codex/config.toml"; then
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
  && python3 -c 'import tomllib, sys; d = tomllib.load(open(sys.argv[1], "rb")); assert d["project_doc_fallback_filenames"] == ["CLAUDE.md"] and d["model"] == "o3"' "${h3}/.codex/config.toml"; then
  ok "既存の複数行配列を期待値へ更新し他キーを保持する"
else
  ng "複数行配列更新" "rc=${rc} body=$(cat "${h3}/.codex/config.toml")"
fi

# 5. 壊れた TOML は上書きせず exit 1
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

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
