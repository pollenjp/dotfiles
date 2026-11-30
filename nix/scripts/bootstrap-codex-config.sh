#!/usr/bin/env bash
# shellcheck shell=bash
#
# Codex CLI の ~/.codex/config.toml に project_doc_fallback_filenames = ["CLAUDE.md"] のみを部分管理する。
#
# tool: codex (dotfiles.codex.enable)
# order: 50
#
# ^ setup.sh が読む道具の名前と実行順。dotfiles.codex.enable が off のホストでは setup.sh が飛ばす。
#
# ## なぜ部分管理するか
#
# ~/.codex/config.toml にはモデル選択・プロファイル・承認ポリシー・MCP サーバーなどユーザー自身や
# Codex CLI が書き換える設定が入る。dotfiles が管理するのは repo 直下の CLAUDE.md を拾うための
# `project_doc_fallback_filenames = ["CLAUDE.md"]` だけとし、既存のキー・テーブル・コメントは一切変えない。
# 変更があるときだけ config.toml.bak.<YYYYMMDD-HHMMSS> へ退避してから原子的に書き換える。
# TOML として壊れているときは上書きせずエラー終了する。

set -eu -o pipefail

config_toml="${HOME}/.codex/config.toml"

if ! command -v python3 &>/dev/null; then
  echo "python3 が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

mkdir -p "$(dirname "${config_toml}")"

had_file=0
if [[ -f ${config_toml} ]]; then
  had_file=1
fi

tmp=$(mktemp "${config_toml}.XXXXXX")
trap 'rm -f "${tmp}"' EXIT

rc=0
python3 - "${config_toml}" "${tmp}" <<'PY' || rc=$?
import os
import re
import sys
import tomllib

src_path = sys.argv[1]
dst_path = sys.argv[2]
WANT_VAL = ["CLAUDE.md"]
WANT_LINE = 'project_doc_fallback_filenames = ["CLAUDE.md"]'

if not os.path.exists(src_path):
    with open(dst_path, "w", encoding="utf-8", newline="\n") as f:
        f.write(WANT_LINE + "\n")
    sys.exit(0)

with open(src_path, "r", encoding="utf-8") as f:
    raw = f.read()

try:
    parsed = tomllib.loads(raw)
except Exception as e:
    print(f"{src_path} が TOML として壊れています: {e}", file=sys.stderr)
    sys.exit(2)

if parsed.get("project_doc_fallback_filenames") == WANT_VAL:
    # 変更不要
    sys.exit(10)

lines = raw.splitlines(keepends=True)
# トップレベル (最初の [table] ヘッダより前) の範囲を特定する
first_table_idx = len(lines)
for idx, line in enumerate(lines):
    if re.match(r"^\s*\[", line):
        first_table_idx = idx
        break

# トップレベルに既存の project_doc_fallback_filenames 定義があれば置換範囲を特定する
key_start = None
key_end = None
for idx in range(first_table_idx):
    if re.match(r"^\s*project_doc_fallback_filenames\s*=", lines[idx]):
        key_start = idx
        # 配列が複数行にわたる場合は閉じる ']' まで含める
        val_part = lines[idx].split("=", 1)[1]
        bracket_depth = val_part.count("[") - val_part.count("]")
        end = idx + 1
        while bracket_depth > 0 and end < first_table_idx:
            bracket_depth += lines[end].count("[") - lines[end].count("]")
            end += 1
        key_end = end
        break

newline = "\r\n" if "\r\n" in raw else "\n"
if key_start is not None:
    new_lines = lines[:key_start] + [WANT_LINE + newline] + lines[key_end:]
else:
    prefix = lines[:first_table_idx]
    suffix = lines[first_table_idx:]
    if prefix and not prefix[-1].endswith(("\n", "\r")):
        prefix[-1] = prefix[-1] + newline
    if suffix and (not prefix or prefix[-1].strip() != ""):
        insert = [WANT_LINE + newline, newline] if not prefix else [WANT_LINE + newline]
    else:
        insert = [WANT_LINE + newline]
    new_lines = prefix + insert + suffix

new_raw = "".join(new_lines)
try:
    check = tomllib.loads(new_raw)
except Exception as e:
    print(f"生成した TOML の検証に失敗しました: {e}", file=sys.stderr)
    sys.exit(2)
if check.get("project_doc_fallback_filenames") != WANT_VAL:
    print("生成した TOML の project_doc_fallback_filenames が期待値と一致しません", file=sys.stderr)
    sys.exit(2)

with open(dst_path, "w", encoding="utf-8", newline="") as f:
    f.write(new_raw)
sys.exit(0)
PY

if [[ ${rc} == 10 ]]; then
  echo "設定済みです: ${config_toml} の project_doc_fallback_filenames"
  exit 0
elif [[ ${rc} != 0 ]]; then
  exit 1
fi

if [[ ${had_file} == 1 ]]; then
  bak="${config_toml}.bak.$(date +%Y%m%d-%H%M%S)"
  cp -p "${config_toml}" "${bak}"
  echo "既存の設定を退避しました: ${bak}"
fi

mv -f "${tmp}" "${config_toml}"
echo "更新しました: ${config_toml} の project_doc_fallback_filenames"
