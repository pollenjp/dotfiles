#!/usr/bin/env bash
# shellcheck shell=bash
#
# Codex CLI の ~/.codex/config.toml に project_doc_fallback_filenames = ["CLAUDE.md"]、
# [tui.keymap.composer] の queue = "tab" / submit = "enter"、および pjp mq 専用ワーカーディレクトリの
# [projects."<path>"] (trust_level = "trusted") を部分管理する。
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
# `project_doc_fallback_filenames = ["CLAUDE.md"]`、`[tui.keymap.composer]` (`queue = "tab"`,
# `submit = "enter"`)、および `pjp mq` 専用ワーカーディレクトリ 1 件の `[projects."<path>"]`
# (`trust_level = "trusted"`) だけとし、既存のキー・テーブル・コメントは一切変えない。
#
# composer のキーは、Enter を「すぐ送る」(submit) にしておく。hc send は文を貼り付けて Enter で送るため、
# Enter を queue にすると、作業中 (task running) の Codex には列に積まれるだけでターンが終わるまで届かない。queue は Codex の
# 既定の Tab に戻す。submit に Ctrl+Enter を足さない: Windows (herdr-app の上の codex.exe) では、改行を含む文を貼ると
# 行の区切りが ConPTY を通って Ctrl+Enter のキーとして届き、submit に Ctrl+Enter があると 1 行ごとに送ってしまう。
# Linux は貼り付けが bracketed paste で届くので当たらないが、Ctrl+Enter を submit に置く利点も無いので、Windows の
# runner (win/runner/src/steps/codex_config.rs) と同じ値にする。
# 前の値 (queue = "enter" / submit = "ctrl-enter"、その後の submit = ["enter", "ctrl-enter"]) の config.toml も、
# この 2 キーだけ書き換えて直す (submit は文字列の "enter" だけを期待値とみなすので、配列も書き換わる)。
# 変更があるときだけ config.toml.bak.<YYYYMMDD-HHMMSS> へ退避してから原子的に書き換える。
# TOML として壊れているときは上書きせずエラー終了する。

set -eu -o pipefail

# dotfiles-ref.LINT.IfChange(mq-worker-dir)
# release 専用ワーカーの既定起動ディレクトリを解決する。
# XDG_STATE_HOME が絶対パスなら <XDG_STATE_HOME>/pjp/mq/worker、未設定・空・相対パスなら ~/.local/state/pjp/mq/worker へフォールバックする。
resolve_mq_worker_dir() {
  local state_dir
  case ${XDG_STATE_HOME-} in
    /*)
      state_dir=${XDG_STATE_HOME%/}
      [[ -n ${state_dir} ]] || state_dir="/"
      ;;
    *)
      state_dir="${HOME%/}/.local/state"
      ;;
  esac
  if [[ ${state_dir} == "/" ]]; then
    printf '/pjp/mq/worker'
  else
    printf '%s/pjp/mq/worker' "${state_dir}"
  fi
}
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/mq_config.rs:mq-worker-dir, nix/scripts/bootstrap-mq-config.sh:mq-worker-dir, nix/scripts/bootstrap-agy-settings.sh:mq-worker-dir, nix/scripts/bootstrap-claude-mq-trust.sh:mq-worker-dir)

config_toml="${HOME}/.codex/config.toml"
mq_worker_dir=$(resolve_mq_worker_dir)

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
python3 - "${config_toml}" "${tmp}" "${mq_worker_dir}" <<'PY' || rc=$?
import json
import os
import re
import sys
import tomllib

src_path = sys.argv[1]
dst_path = sys.argv[2]
trust_project = sys.argv[3]
WANT_FALLBACK = ["CLAUDE.md"]
WANT_FALLBACK_LINE = 'project_doc_fallback_filenames = ["CLAUDE.md"]'
WANT_COMPOSER_HEADER = "[tui.keymap.composer]"
# 値は文字列 (キー 1 つ) か文字列のリスト (別のキーの並び)。toml_value() で TOML の値の字に直す。
WANT_COMPOSER_ITEMS = [
    ("queue", "tab"),
    ("submit", "enter"),
]
WANT_TRUST_KEY = "trust_level"
WANT_TRUST_VALUE = "trusted"


def toml_value(v) -> str:
    # JSON の文字列と配列の字は、そのまま TOML 1.0 の基本文字列と配列になる (UTF-8 も維持する)。
    return json.dumps(v, ensure_ascii=False)


def strip_toml_comment(line: str) -> str:
    in_double = False
    in_single = False
    escaped = False
    for idx, ch in enumerate(line):
        if in_double:
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == '"':
                in_double = False
        elif in_single:
            if ch == "'":
                in_single = False
        else:
            if ch == '"':
                in_double = True
            elif ch == "'":
                in_single = True
            elif ch == "#":
                return line[:idx].strip()
    return line.strip()


def split_table_segments(inner: str) -> list[str] | None:
    segments: list[str] = []
    cur: list[str] = []
    in_double = False
    in_single = False
    escaped = False
    for ch in inner:
        if in_double:
            cur.append(ch)
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == '"':
                in_double = False
        elif in_single:
            cur.append(ch)
            if ch == "'":
                in_single = False
        else:
            if ch == '"':
                in_double = True
                cur.append(ch)
            elif ch == "'":
                in_single = True
                cur.append(ch)
            elif ch == ".":
                seg = "".join(cur).strip()
                if not seg:
                    return None
                segments.append(seg)
                cur = []
            else:
                cur.append(ch)
    if in_double or in_single:
        return None
    seg = "".join(cur).strip()
    if not seg:
        return None
    segments.append(seg)
    unquoted: list[str] = []
    for seg in segments:
        if len(seg) >= 2 and seg[0] == '"' and seg[-1] == '"':
            try:
                parsed_seg = tomllib.loads(f"k = {seg}")["k"]
            except Exception:
                return None
            if not isinstance(parsed_seg, str):
                return None
            unquoted.append(parsed_seg)
        elif len(seg) >= 2 and seg[0] == "'" and seg[-1] == "'":
            unquoted.append(seg[1:-1])
        else:
            unquoted.append(seg)
    return unquoted


def parse_table_header(line: str, project_path: str) -> str:
    """'target_composer', 'target_project', 'other', 'none' を返す。"""
    s = strip_toml_comment(line)
    if not s.startswith("["):
        return "none"
    if s.startswith("[[") and s.endswith("]]"):
        return "other"
    if s.endswith("]"):
        inner = s[1:-1].strip()
        segs = split_table_segments(inner)
        if segs is None:
            return "none"
        if segs == ["tui", "keymap", "composer"]:
            return "target_composer"
        if segs == ["projects", project_path]:
            return "target_project"
        return "other"
    return "none"


def is_fallback_ok(parsed: dict) -> bool:
    return parsed.get("project_doc_fallback_filenames") == WANT_FALLBACK


def get_composer_table(parsed: dict) -> dict | None:
    tui = parsed.get("tui")
    if not isinstance(tui, dict):
        return None
    keymap = tui.get("keymap")
    if not isinstance(keymap, dict):
        return None
    composer = keymap.get("composer")
    if not isinstance(composer, dict):
        return None
    return composer


def is_composer_ok(parsed: dict) -> bool:
    composer = get_composer_table(parsed)
    if composer is None:
        return False
    return all(composer.get(k) == v for k, v in WANT_COMPOSER_ITEMS)


def is_project_trust_ok(parsed: dict, project_path: str) -> bool:
    projects = parsed.get("projects")
    if not isinstance(projects, dict):
        return False
    entry = projects.get(project_path)
    if not isinstance(entry, dict):
        return False
    return entry.get(WANT_TRUST_KEY) == WANT_TRUST_VALUE


def find_key_range(lines: list[str], start: int, end: int, key: str) -> tuple[int, int] | None:
    pattern = re.compile(rf'''^\s*(?:{re.escape(key)}|"{re.escape(key)}"|'{re.escape(key)}')\s*=''')
    for idx in range(start, end):
        if pattern.match(lines[idx]):
            val_part = strip_toml_comment(lines[idx]).split("=", 1)[1].strip()
            range_end = idx + 1
            if val_part.startswith('"""'):
                if val_part.count('"""') < 2:
                    while range_end < end:
                        if '"""' in lines[range_end]:
                            range_end += 1
                            break
                        range_end += 1
            elif val_part.startswith("'''"):
                if val_part.count("'''") < 2:
                    while range_end < end:
                        if "'''" in lines[range_end]:
                            range_end += 1
                            break
                        range_end += 1
            else:
                bracket_depth = val_part.count("[") - val_part.count("]")
                while bracket_depth > 0 and range_end < end:
                    clean = strip_toml_comment(lines[range_end])
                    bracket_depth += clean.count("[") - clean.count("]")
                    range_end += 1
            return (idx, range_end)
    return None


if not os.path.exists(src_path):
    body = (
        WANT_FALLBACK_LINE
        + "\n\n"
        + WANT_COMPOSER_HEADER
        + "\n"
        + "".join(f"{k} = {toml_value(v)}\n" for k, v in WANT_COMPOSER_ITEMS)
        + "\n"
        + f"[projects.{toml_value(trust_project)}]\n"
        + f"{WANT_TRUST_KEY} = {toml_value(WANT_TRUST_VALUE)}\n"
    )
    try:
        check = tomllib.loads(body)
    except Exception as e:
        print(f"生成した TOML の検証に失敗しました: {e}", file=sys.stderr)
        sys.exit(2)
    if not (
        is_fallback_ok(check)
        and is_composer_ok(check)
        and is_project_trust_ok(check, trust_project)
    ):
        print("生成した TOML の検証に失敗しました", file=sys.stderr)
        sys.exit(2)
    with open(dst_path, "w", encoding="utf-8", newline="\n") as f:
        f.write(body)
    sys.exit(0)

with open(src_path, "r", encoding="utf-8", newline="") as f:
    raw = f.read()

try:
    parsed = tomllib.loads(raw)
except Exception as e:
    print(f"{src_path} が TOML として壊れています: {e}", file=sys.stderr)
    sys.exit(2)

fallback_ok = is_fallback_ok(parsed)
composer_ok = is_composer_ok(parsed)
project_ok = is_project_trust_ok(parsed, trust_project)

if fallback_ok and composer_ok and project_ok:
    # 変更不要
    sys.exit(10)

newline = "\r\n" if "\r\n" in raw else "\n"
lines = raw.splitlines(keepends=True)

# 1. トップレベルの project_doc_fallback_filenames
if not fallback_ok:
    first_table_idx = len(lines)
    for idx, line in enumerate(lines):
        if parse_table_header(line, trust_project) != "none":
            first_table_idx = idx
            break

    found = find_key_range(lines, 0, first_table_idx, "project_doc_fallback_filenames")
    if found is not None:
        key_start, key_end = found
        lines = lines[:key_start] + [WANT_FALLBACK_LINE + newline] + lines[key_end:]
    else:
        prefix = lines[:first_table_idx]
        suffix = lines[first_table_idx:]
        if prefix and not prefix[-1].endswith(("\n", "\r")):
            prefix[-1] = prefix[-1] + newline
        if suffix and (not prefix or prefix[-1].strip() != ""):
            insert = [WANT_FALLBACK_LINE + newline, newline] if not prefix else [WANT_FALLBACK_LINE + newline]
        else:
            insert = [WANT_FALLBACK_LINE + newline]
        lines = prefix + insert + suffix

# 2. [tui.keymap.composer] の queue / submit
if not composer_ok:
    tui = parsed.get("tui")
    if tui is not None and not isinstance(tui, dict):
        print(f"{src_path} の tui がテーブルではないため更新できません", file=sys.stderr)
        sys.exit(2)
    keymap = tui.get("keymap") if isinstance(tui, dict) else None
    if keymap is not None and not isinstance(keymap, dict):
        print(f"{src_path} の tui.keymap がテーブルではないため更新できません", file=sys.stderr)
        sys.exit(2)
    composer = keymap.get("composer") if isinstance(keymap, dict) else None
    if composer is not None and not isinstance(composer, dict):
        print(f"{src_path} の tui.keymap.composer がテーブルではないため更新できません", file=sys.stderr)
        sys.exit(2)

    sec_start = None
    for idx, line in enumerate(lines):
        if parse_table_header(line, trust_project) == "target_composer":
            sec_start = idx
            break

    if sec_start is not None:
        sec_end = len(lines)
        for idx in range(sec_start + 1, len(lines)):
            if parse_table_header(lines[idx], trust_project) != "none":
                sec_end = idx
                break

        for k, v in WANT_COMPOSER_ITEMS:
            if isinstance(composer, dict) and composer.get(k) == v:
                continue
            want_kv_line = f"{k} = {toml_value(v)}{newline}"
            found = find_key_range(lines, sec_start + 1, sec_end, k)
            if found is not None:
                k_start, k_end = found
                lines = lines[:k_start] + [want_kv_line] + lines[k_end:]
                sec_end += 1 - (k_end - k_start)
            else:
                ins_idx = sec_end
                while ins_idx > sec_start + 1 and lines[ins_idx - 1].strip() == "":
                    ins_idx -= 1
                if ins_idx > 0 and not lines[ins_idx - 1].endswith(("\n", "\r")):
                    lines[ins_idx - 1] = lines[ins_idx - 1] + newline
                lines = lines[:ins_idx] + [want_kv_line] + lines[ins_idx:]
                sec_end += 1
    else:
        if composer is not None:
            print(
                f"{src_path} の tui.keymap.composer が [tui.keymap.composer] 以外の形式 (インラインテーブルまたはドットキー) で既に定義されているため自動更新できません。手で直してください。",
                file=sys.stderr,
            )
            sys.exit(2)
        if lines and not lines[-1].endswith(("\n", "\r")):
            lines[-1] = lines[-1] + newline
        if lines and lines[-1].strip() != "":
            lines.append(newline)
        lines.append(WANT_COMPOSER_HEADER + newline)
        for k, v in WANT_COMPOSER_ITEMS:
            lines.append(f"{k} = {toml_value(v)}{newline}")

# 3. [projects."<trust_project>"] の trust_level = "trusted"
if not project_ok:
    projects = parsed.get("projects")
    if projects is not None and not isinstance(projects, dict):
        print(f"{src_path} の projects がテーブルではないため更新できません", file=sys.stderr)
        sys.exit(2)
    proj_entry = projects.get(trust_project) if isinstance(projects, dict) else None
    if proj_entry is not None and not isinstance(proj_entry, dict):
        print(
            f"{src_path} の projects.{toml_value(trust_project)} がテーブルではないため更新できません",
            file=sys.stderr,
        )
        sys.exit(2)

    sec_start = None
    for idx, line in enumerate(lines):
        if parse_table_header(line, trust_project) == "target_project":
            sec_start = idx
            break

    want_kv_line = f"{WANT_TRUST_KEY} = {toml_value(WANT_TRUST_VALUE)}{newline}"
    if sec_start is not None:
        sec_end = len(lines)
        for idx in range(sec_start + 1, len(lines)):
            if parse_table_header(lines[idx], trust_project) != "none":
                sec_end = idx
                break

        found = find_key_range(lines, sec_start + 1, sec_end, WANT_TRUST_KEY)
        if found is not None:
            k_start, k_end = found
            lines = lines[:k_start] + [want_kv_line] + lines[k_end:]
        else:
            ins_idx = sec_end
            while ins_idx > sec_start + 1 and lines[ins_idx - 1].strip() == "":
                ins_idx -= 1
            if ins_idx > 0 and not lines[ins_idx - 1].endswith(("\n", "\r")):
                lines[ins_idx - 1] = lines[ins_idx - 1] + newline
            lines = lines[:ins_idx] + [want_kv_line] + lines[ins_idx:]
    else:
        if proj_entry is not None:
            print(
                f"{src_path} の projects.{toml_value(trust_project)} が [projects.{toml_value(trust_project)}] 以外の形式 (インラインテーブルまたはドットキー) で既に定義されているため自動更新できません。手で直してください。",
                file=sys.stderr,
            )
            sys.exit(2)
        if lines and not lines[-1].endswith(("\n", "\r")):
            lines[-1] = lines[-1] + newline
        if lines and lines[-1].strip() != "":
            lines.append(newline)
        lines.append(f"[projects.{toml_value(trust_project)}]{newline}")
        lines.append(want_kv_line)

new_raw = "".join(lines)
try:
    check = tomllib.loads(new_raw)
except Exception as e:
    print(f"生成した TOML の検証に失敗しました: {e}", file=sys.stderr)
    sys.exit(2)
if not (
    is_fallback_ok(check)
    and is_composer_ok(check)
    and is_project_trust_ok(check, trust_project)
):
    print(
        "生成した TOML の project_doc_fallback_filenames・[tui.keymap.composer]・[projects.<worker>] が期待値と一致しません",
        file=sys.stderr,
    )
    sys.exit(2)

with open(dst_path, "w", encoding="utf-8", newline="") as f:
    f.write(new_raw)
sys.exit(0)
PY

if [[ ${rc} == 10 ]]; then
  echo "設定済みです: ${config_toml} の project_doc_fallback_filenames・[tui.keymap.composer]・[projects]"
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
echo "更新しました: ${config_toml} の project_doc_fallback_filenames・[tui.keymap.composer]・[projects]"
