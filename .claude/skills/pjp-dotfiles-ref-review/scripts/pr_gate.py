#!/usr/bin/env python3
"""PR を出す前に、repo の review の skill が今の HEAD を確かめ終えたかを見る門。

python3 (3.8 以降) の標準ライブラリだけで動く。repo の skill のディレクトリ (<skills>/<skill>/scripts/pr_gate.py) に置く。
skill の名前は置き場所から決まる (この script の 2 つ上のディレクトリの名前。そこに SKILL.md が要る)。

    python3 pr_gate.py hook [--agent claude|codex|agy]
        PreToolUse の hook。stdin の JSON からコマンドを読み、gh pr create・gh pr new・gh pr ready を、印の無い commit では
        止める。agent ごとの入力と出力の形は --agent で選ぶ (既定は claude)
    python3 pr_gate.py hook-config --agent claude|codex|agy [--write <設定のファイル>]
        hook の登録の JSON を出す。--write を付けると、そのファイルにまとめて書く (ほかの設定は残す。パスはそのファイルの
        置き場所から数える)
    python3 pr_gate.py check-hook --agent claude|codex|agy --settings <設定のファイル>
        登録の matcher がコマンドを流すツールに当たるかを見て、登録した command をそのまま流し、止めるべきコマンドを
        止め、通すべきコマンドを通すかを確かめる
    python3 pr_gate.py mark [--note <文>]
        今の HEAD に「確かめ終えた」印を付ける。review の skill の最後に流す。commit していない変更があれば付けない
    python3 pr_gate.py status
        今の HEAD に印があるかを出す (あれば 0、無ければ 1)

印は git の中 (git rev-parse --git-common-dir の下の ref-review/<skill>/<commit の SHA>.json) に書く。repo には入らず、同じ
repo の worktree どうしで共有する。90 日より古い印は、印を付けるときに消す。

hook の決まり:

- 止めるのは、gh が pr create・pr new・pr ready として起こされるコマンド。引用符の中の字 (git commit -m 'gh pr create')・
  コメント・heredoc の本文は数えず、bash -c '…'・$(…)・`…`・展開される heredoc の中と、env・timeout・sudo・op run -- など
  で包んだものは数える。gh pr ready --undo と、--help・-h・--dry-run を付けたものは止めない
- 見る commit は、gh pr create --head <branch> ならその branch、gh pr ready <branch> ならその branch、ほかは HEAD。
  gh pr ready <番号か URL> は手元の commit と結べないので見ない。repo は、コマンドの中の cd・pushd の先 (サブシェルの中の
  cd は外に漏らさない) で決める
- 確かめの要らない PR (文書だけなど) は、コマンドに REF_REVIEW_SKIP='<わけ>' (空でないわけ。PowerShell では
  $env:REF_REVIEW_SKIP='<わけ>') を書けば通す
- Claude Code は Bash と PowerShell の 2 つの tool でコマンドを流すので、両方を見る (PowerShell の文も sh の字句として読む)
- その repo の外 (ほかの repo・git の repo の外・cd の先が読めない) で打つ gh は止めない
- 自分が落ちても止めない。Claude Code には終了コード 1 (止めない失敗。画面に注意が出る) を返し、Codex には 0 (0 と 2 の
  ほかの扱いが文書に無いので、止めない側に倒す)、agy には allow を返す。終了コード 2 (「止める」) は、どの道でも返さない
- 登録の command は、python3 が動かないホスト (無い・Windows の WindowsApps の stub のように何もしない呼び出しが 0 で終わらない)
  では、この script を起こさずに黙って通す (Claude Code・Codex は終了コード 0 で何も出さず、agy は allow だけを出す)。そこで
  門を効かせるのは、ホストの側の hook の役目
- gh api で PR を作るコマンドは見ない
"""

from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import time
from pathlib import Path

AGENTS = ("claude", "codex", "agy")
# agent がコマンドを流すツールの名前。hook の matcher にはこれを | でつないで並べ、hook の入力はこの名前のツールのものだけを
# 読む (Codex の 4 つは、版によって違う名前を並べたもの)
SHELL_TOOLS = {
    "claude": ("Bash", "PowerShell"),
    "codex": ("Bash", "shell", "exec_command", "shell_command"),
    "agy": ("run_command",),
}
# 登録の matcher が当たらなければならない名前 (agent がコマンドのツールを matcher に当てるときの名前。Codex は shell の
# コマンドも exec_command も Bash として当てる)。当たらないと hook が起きず、門が黙って開いたままになる
MATCHED_TOOLS = {
    "claude": ("Bash", "PowerShell"),
    "codex": ("Bash",),
    "agy": ("run_command",),
}
SKIP_VAR = "REF_REVIEW_SKIP"
# check-hook が、印のある HEAD でも止める側を確かめるための印 (印を見ないだけで、通る道は増えない)
IGNORE_MARKS_VAR = "REF_REVIEW_IGNORE_MARKS"
MARK_DIR = "ref-review"
KEEP_DAYS = 90
GATED = ("create", "new", "ready")
NOT_GATED_FLAGS = ("--help", "-h", "--dry-run")
SHELLS = ("sh", "bash", "zsh", "dash", "ksh", "mksh", "ash", "fish")
POWERSHELLS = ("pwsh", "powershell")
# 後ろに来るコマンドの前に置ける shell の予約語
KEYWORDS = ("!", "{", "if", "then", "else", "elif", "do", "while", "until")
# 後ろのコマンドを起こすだけのコマンドと、値を取るオプション (オプションと値を読み飛ばした次の語が、起こされるコマンド)
WRAPPER_OPTIONS = {
    "env": ("-u", "-C", "-S", "--unset", "--chdir", "--split-string"),
    "sudo": ("-u", "-g", "-h", "-p", "-C", "-D", "-T", "-r", "-t", "-U", "--user", "--group", "--host", "--prompt", "--chdir"),
    "doas": ("-u", "-C"),
    "timeout": ("-s", "-k", "--signal", "--kill-after"),
    "nice": ("-n", "--adjustment"),
    "ionice": ("-c", "-n", "-p", "-P", "-u", "--class", "--classdata"),
    "stdbuf": ("-i", "-o", "-e", "--input", "--output", "--error"),
    "xargs": ("-n", "-I", "-L", "-P", "-s", "-d", "-E", "-a", "--max-args", "--replace", "--max-lines", "--max-procs"),
    "time": ("-f", "-o", "--format", "--output"),
    "exec": ("-a",),
    "caffeinate": ("-w", "-t"),
    "command": (),
    "builtin": (),
    "nohup": (),
}
ASSIGNMENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*=")
# _clean が、展開される heredoc の本文の置き場所に入れる印 (私用領域の字で、コマンドの字とぶつからない)
BODY_START = "\ue000"
BODY_END = "\ue001"
# repo を決める git の環境変数 (-C より先に効くので、外から渡ってきても使わない)
GIT_REPO_ENV = (
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
)
MAX_DEPTH = 4


class GateError(Exception):
    """門が自分の置き場所や git を読めないとき"""


###########
# git の道 #
###########


def _git(cwd: Path, *args: str) -> str | None:
    """git -C <cwd> <args> の stdout (前後の空白を除く)。失敗したら None"""
    env = {k: v for k, v in os.environ.items() if k not in GIT_REPO_ENV}
    env["GIT_OPTIONAL_LOCKS"] = "0"
    try:
        proc = subprocess.run(
            ["git", "-c", "color.ui=never", "-C", str(cwd), *args],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            timeout=20,
        )
    except FileNotFoundError as e:
        raise GateError("git が見つかりません") from e
    if proc.returncode != 0:
        return None
    return proc.stdout.decode("utf-8", "replace").strip()


def _common_dir(cwd: Path) -> Path | None:
    """cwd の repo の git の共通ディレクトリ (worktree どうしで同じ)。repo でなければ None"""
    if not cwd.is_dir():
        return None
    out = _git(cwd, "rev-parse", "--git-common-dir")
    if not out:
        return None
    path = Path(out)
    if not path.is_absolute():
        path = cwd / path
    return path.resolve()


def _commit(cwd: Path, rev: str) -> str | None:
    if rev.startswith("-"):
        return None
    return _git(cwd, "rev-parse", "--verify", "--quiet", f"{rev}^{{commit}}") or None


#############
# skill と印 #
#############


def _skill_dir() -> Path:
    return Path(__file__).resolve().parent.parent


def _skill_name() -> str:
    skill_dir = _skill_dir()
    if not (skill_dir / "SKILL.md").is_file():
        raise GateError(f"{skill_dir} に SKILL.md がありません (この script は <skills>/<skill>/scripts/ に置く)")
    return skill_dir.name


def _toplevel() -> Path:
    top = _git(_skill_dir(), "rev-parse", "--show-toplevel")
    if not top:
        raise GateError(f"{_skill_dir()} が git の repo の中にありません")
    return Path(top)


def _relative(path: Path, base: Path) -> str:
    try:
        return Path(os.path.relpath(str(path), str(base))).as_posix()
    except ValueError as e:  # Windows でドライブが違う
        raise GateError(f"{path} を {base} からの相対パスにできません") from e


def _mark_path(common: Path, skill: str, sha: str) -> Path:
    return common / MARK_DIR / skill / f"{sha}.json"


################################
# コマンドの中の gh pr を見つける #
################################


class Gated:
    """止める候補の gh pr。cwd か rev が None なら、手元と結べないので見ない"""

    def __init__(self, cwd: str | None, rev: str | None) -> None:
        self.cwd = cwd
        self.rev = rev


class Scan:
    def __init__(self) -> None:
        self.gated: list[Gated] = []
        self.skip = False


class Command:
    """1 つのコマンド: 語の並びと、その前に動く $(…)・`…`・展開される heredoc の中身"""

    def __init__(self) -> None:
        self.words: list[str] = []
        self.subs: list[str] = []


def _basename(word: str) -> str:
    base = word.replace("\\", "/").rsplit("/", 1)[-1]
    if base.lower().endswith(".exe"):
        base = base[:-4]
    return base


def _heredoc_word(text: str, j: int) -> tuple[str, int, bool]:
    """<< の後ろの終わりの印 (引用符と \\ を外したもの)・その次の位置・引用符か \\ で囲んだか (囲めば本文を展開しない)"""
    word = []
    quoted = False
    n = len(text)
    while j < n:
        c = text[j]
        if c in "'\"":
            end = text.find(c, j + 1)
            if end < 0:
                return "", j, True
            word.append(text[j + 1 : end])
            quoted = True
            j = end + 1
            continue
        if c == "\\" and j + 1 < n:
            word.append(text[j + 1])
            quoted = True
            j += 2
            continue
        if c.isspace() or c in ";&|<>()":
            break
        word.append(c)
        j += 1
    return "".join(word), j, quoted


def _heredoc_op(text: str, i: int) -> tuple[bool, str, int, bool] | None:
    """text[i:] が heredoc の << なら (タブを外すか, 終わりの印, 次の位置, 囲んだか)。<<< と、印の無い << は None"""
    if text.startswith("<<<", i) or not text.startswith("<<", i):
        return None
    j = i + 2
    strip_tabs = j < len(text) and text[j] == "-"
    if strip_tabs:
        j += 1
    while j < len(text) and text[j] in " \t":
        j += 1
    word, j, quoted = _heredoc_word(text, j)
    if not word:
        return None
    return strip_tabs, word, j, quoted


def _skip_body(text: str, i: int, strip_tabs: bool, word: str) -> tuple[int, str]:
    """heredoc の本文を、終わりの印の行まで読み飛ばす。(次の位置, 本文)"""
    body = []
    n = len(text)
    while i < n:
        end = text.find("\n", i)
        line = text[i:] if end < 0 else text[i:end]
        i = n if end < 0 else end + 1
        line = line.rstrip("\r")
        if (line.lstrip("\t") if strip_tabs else line) == word:
            break
        body.append(line)
    return i, "\n".join(body)


def _arith_end(text: str, start: int) -> int:
    """$(( の後ろ (start) から、閉じる )) の次の位置"""
    depth = 2
    i = start
    while i < len(text):
        if text[i] == "(":
            depth += 1
        elif text[i] == ")":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return len(text)


def _backtick_end(text: str, start: int) -> int:
    """` の後ろ (start) から、閉じる ` の位置 (\\ で逃がしたものは飛ばす)"""
    i = start
    while i < len(text) and text[i] != "`":
        i += 2 if text[i] == "\\" else 1
    return min(i, len(text))


def _closing_paren(text: str, start: int) -> int:
    """$( の後ろ (start) から、閉じる ) の位置。引用符・heredoc の本文・$((…)) の中の括弧は数えない。無ければ len(text)"""
    depth = 1
    quote = ""
    pending: list[tuple[bool, str]] = []
    i = start
    n = len(text)
    while i < n:
        c = text[i]
        if quote == "'":
            if c == "'":
                quote = ""
            i += 1
            continue
        if c == "\\":
            i += 2
            continue
        if quote == '"':
            if c == '"':
                quote = ""
            i += 1
            continue
        if c == "\n" and pending:
            i += 1
            for strip_tabs, word in pending:
                i, _ = _skip_body(text, i, strip_tabs, word)
            pending = []
            continue
        if c in "'\"":
            quote = c
        elif text.startswith("$((", i):
            i = _arith_end(text, i + 3)
            continue
        elif text.startswith("<<", i):
            op = _heredoc_op(text, i)
            if op is not None:
                pending.append((op[0], op[1]))
                i = op[2]
                continue
            i += 3 if text.startswith("<<<", i) else 2
            continue
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return n


def _clean(text: str) -> tuple[str, list[str]]:
    """引用符の外の、行の続き (\\ と改行)・コメント (語の頭の # から行末)・heredoc の本文を除く。

    展開される heredoc (終わりの印を囲まないもの) の本文は bodies に入れ、<< の後ろに印 (BODY_START 番号 BODY_END) を残す
    (本文の $(…) は、その heredoc を読むコマンドの前に動く)。$((…)) の中の << は heredoc にしない
    """
    out: list[str] = []
    bodies: list[str] = []
    quote = ""
    prev = "\n"
    arith = 0
    pending: list[tuple[bool, str, int | None]] = []
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if quote:
            out.append(c)
            if c == "\\" and quote == '"' and i + 1 < n:
                out.append(text[i + 1])
                prev = text[i + 1]
                i += 2
                continue
            if c == quote:
                quote = ""
            prev = c
            i += 1
            continue
        if c == "\n":
            out.append(c)
            prev = c
            i += 1
            for strip_tabs, word, index in pending:
                i, body = _skip_body(text, i, strip_tabs, word)
                if index is not None:
                    bodies[index] = body
            pending = []
            continue
        if c == "\\" and i + 1 < n:
            if text[i + 1] == "\n":  # 行の続き
                i += 2
                continue
            out.append(c)
            out.append(text[i + 1])
            prev = text[i + 1]
            i += 2
            continue
        if c in "'\"":
            quote = c
            out.append(c)
            prev = c
            i += 1
            continue
        if text.startswith("$((", i):
            arith += 1
            out.append("$((")
            prev = "("
            i += 3
            continue
        if arith and text.startswith("))", i):
            arith -= 1
            out.append("))")
            prev = ")"
            i += 2
            continue
        if c == "#" and (prev.isspace() or prev in ";&|()<>`"):
            end = text.find("\n", i)
            if end < 0:
                break
            i = end
            continue
        if text.startswith("<<<", i):
            out.append("<<<")
            prev = "<"
            i += 3
            continue
        op = None if arith else _heredoc_op(text, i)
        if op is not None:
            strip_tabs, word, j, quoted = op
            out.append(text[i:j])
            if quoted:
                pending.append((strip_tabs, word, None))
            else:
                pending.append((strip_tabs, word, len(bodies)))
                out.append(f"{BODY_START}{len(bodies)}{BODY_END}")
                bodies.append("")
            prev = "x"
            i = j
            continue
        out.append(c)
        prev = c
        i += 1
    return "".join(out), bodies


def _substitutions(text: str, quotes: bool = True) -> list[str]:
    """$(…) と `…` の中身。一重引用符の中と \\ で逃がした ` は数えず、二重引用符の中は数える (shell と同じ)。

    quotes=False は heredoc の本文 (引用符は字のまま)
    """
    found = []
    quote = ""
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if quote == "'":
            if c == "'":
                quote = ""
            i += 1
            continue
        if c == "\\":
            i += 2
            continue
        if quotes and quote == '"' and c == '"':
            quote = ""
        elif quotes and not quote and c in "'\"":
            quote = c
        elif text.startswith("$((", i):
            i = _arith_end(text, i + 3)
            continue
        elif text.startswith("$(", i):
            end = _closing_paren(text, i + 2)
            found.append(text[i + 2 : end])
            i = end + 1
            continue
        elif c == "`":
            end = _backtick_end(text, i + 1)
            found.append(text[i + 1 : end])
            i = end + 1
            continue
        i += 1
    return found


def _double_quoted(text: str, i: int) -> tuple[int, str, list[str]]:
    """" の後ろ (i) から、閉じる " の次の位置・中の字・中の $(…) と `…` の中身"""
    out = []
    subs = []
    n = len(text)
    while i < n and text[i] != '"':
        c = text[i]
        if c == "\\" and i + 1 < n and text[i + 1] in '"\\$`\n':
            if text[i + 1] != "\n":
                out.append(text[i + 1])
            i += 2
            continue
        if text.startswith("$((", i):
            end = _arith_end(text, i + 3)
            out.append(text[i:end])
            i = end
            continue
        if text.startswith("$(", i):
            end = _closing_paren(text, i + 2)
            subs.append(text[i + 2 : end])
            out.append(text[i : end + 1])
            i = end + 1
            continue
        if c == "`":
            end = _backtick_end(text, i + 1)
            subs.append(text[i + 1 : end])
            out.append(text[i : end + 1])
            i = end + 1
            continue
        out.append(c)
        i += 1
    return i + 1, "".join(out), subs


def _lex(text: str, bodies: list[str]) -> list:
    """_clean した字を、コマンド (Command) とサブシェルの開き閉じ ("(" と ")") の並びに分ける"""
    items: list = []
    command = Command()
    word: list[str] = []
    in_word = False

    def end_word() -> None:
        nonlocal word, in_word
        if in_word:
            command.words.append("".join(word))
        word = []
        in_word = False

    def end_command() -> None:
        nonlocal command
        end_word()
        if command.words or command.subs:
            items.append(command)
        command = Command()

    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if c == BODY_START:
            end = text.find(BODY_END, i)
            command.subs.extend(_substitutions(bodies[int(text[i + 1 : end])], quotes=False))
            i = end + 1
        elif c in " \t\r":
            end_word()
            i += 1
        elif c in "\n;|":
            end_command()
            i += 1
        elif c == "&":
            if text.startswith("&>", i):  # &> <file> (出力の向け先)
                end_word()
                j = i + 2
                while j < n and text[j] == ">":
                    j += 1
                command.words.append(text[i:j])
                i = j
            else:
                end_command()
                i += 1
        elif c in "()":
            end_command()
            items.append(c)
            i += 1
        elif c in "<>":
            end_word()
            j = i + 1
            while j < n and text[j] in "<>&":
                j += 1
            command.words.append(text[i:j])
            i = j
        elif c == "\\":
            if i + 1 < n:
                word.append(text[i + 1])
                in_word = True
            i += 2
        elif c == "'":
            end = text.find("'", i + 1)
            end = n if end < 0 else end
            word.append(text[i + 1 : end])
            in_word = True
            i = end + 1
        elif c == '"':
            i, inner, subs = _double_quoted(text, i + 1)
            word.append(inner)
            command.subs.extend(subs)
            in_word = True
        elif text.startswith("$((", i):
            end = _arith_end(text, i + 3)
            word.append(text[i:end])
            in_word = True
            i = end
        elif text.startswith("$(", i):
            end = _closing_paren(text, i + 2)
            command.subs.append(text[i + 2 : end])
            word.append(text[i : end + 1])
            in_word = True
            i = end + 1
        elif c == "`":
            end = _backtick_end(text, i + 1)
            command.subs.append(text[i + 1 : end])
            word.append(text[i : end + 1])
            in_word = True
            i = end + 1
        else:
            word.append(c)
            in_word = True
            i += 1
    end_command()
    return items


def _shell_script(args: list[str]) -> str | None:
    """sh -c '<script>' の <script> (-c が無ければ None)"""
    saw_c = False
    skip_next = False
    for arg in args:
        if skip_next:
            skip_next = False
            continue
        if arg in ("-o", "+o", "-O", "+O"):
            skip_next = True
            continue
        if arg.startswith("-") or arg.startswith("+"):
            if not arg.startswith("--") and "c" in arg[1:]:
                saw_c = True
            continue
        return arg if saw_c else None
    return None


def _after(args: list[str], flags: tuple[str, ...]) -> list[str] | None:
    """args の中の、flags のどれかより後ろ (無ければ None)"""
    for i, arg in enumerate(args):
        if arg.lower() in flags:
            return args[i + 1 :]
    return None


def _wrapped(program: str, args: list[str]) -> list[str]:
    """包むコマンド (env・sudo・timeout など) の、オプションと値を読み飛ばした後ろ (起こされるコマンド)"""
    value_options = WRAPPER_OPTIONS[program]
    i = 0
    while i < len(args):
        arg = args[i]
        if arg == "--":
            i += 1
            break
        if program == "env" and ASSIGNMENT.match(arg):
            i += 1
        elif arg.startswith("-") and arg != "-":
            i += 2 if arg in value_options else 1
        else:
            break
    rest = args[i:]
    return rest[1:] if program == "timeout" else rest  # timeout は <時間> の後ろ


def _cd(cwd: str | None, args: list[str]) -> str | None:
    """cd・pushd の行き先。読めなければ (cd -・変数・置き換え) None"""
    if cwd is None:
        return None
    k = 0
    while k < len(args) and args[k].startswith("-") and args[k] != "-":
        k += 1
        if args[k - 1] == "--":
            break
    if k >= len(args):
        target = os.path.expanduser("~")
    else:
        word = args[k]
        if word == "-" or "$" in word or "`" in word:
            return None
        target = os.path.expanduser(word)
    if not os.path.isabs(target):
        target = os.path.join(cwd, target)
    return os.path.normpath(target)


def _drop_repo_flags(args: list[str]) -> list[str]:
    """gh の -R / --repo とその値を除く"""
    rest = []
    skip_next = False
    for arg in args:
        if skip_next:
            skip_next = False
            continue
        if arg in ("-R", "--repo"):
            skip_next = True
            continue
        if arg.startswith("--repo=") or (arg.startswith("-R") and len(arg) > 2):
            continue
        rest.append(arg)
    return rest


def _flag_value(args: list[str], short: str, long: str) -> str | None:
    for i, arg in enumerate(args):
        if arg in (short, long) and i + 1 < len(args):
            return args[i + 1]
        if arg.startswith(long + "="):
            return arg[len(long) + 1 :]
        if arg.startswith(short) and len(arg) > len(short) and not arg.startswith("--"):
            return arg[len(short) :]
    return None


def _scan_gh(args: list[str], scan: Scan, cwd: str | None) -> None:
    rest = _drop_repo_flags(args)
    if len(rest) < 2 or rest[0] != "pr" or rest[1] not in GATED:
        return
    flags = rest[2:]
    if any(flag in NOT_GATED_FLAGS for flag in flags):
        return
    if rest[1] == "ready":
        if "--undo" in flags:
            return
        target = next((f for f in flags if not f.startswith("-")), None)
        if target is None:
            scan.gated.append(Gated(cwd, "HEAD"))
        elif target.isdigit() or target.startswith("#") or "://" in target:
            scan.gated.append(Gated(cwd, None))  # PR の番号・URL は手元の commit と結べない
        else:
            scan.gated.append(Gated(cwd, target))
        return
    head = _flag_value(flags, "-H", "--head")
    if head is not None:
        scan.gated.append(Gated(cwd, head.split(":", 1)[-1]))  # <owner>:<branch> も受ける
        return
    scan.gated.append(Gated(cwd, "HEAD"))


def _skip_reason(word: str) -> str | None:
    """REF_REVIEW_SKIP=<わけ> (sh) か $env:REF_REVIEW_SKIP=<わけ> (PowerShell。$env: と名前の大文字小文字は問わない) の語なら
    わけ。ほかは None"""
    if word.startswith(SKIP_VAR + "="):
        return word[len(SKIP_VAR) + 1 :]
    powershell = f"$env:{SKIP_VAR}="
    if word[: len(powershell)].lower() == powershell.lower():
        return word[len(powershell) :]
    return None


def _scan_skip(words: list[str], scan: Scan) -> None:
    for word in words:
        reason = _skip_reason(word)
        if reason is not None and reason.strip():
            scan.skip = True


def _scan_argv(argv: list[str], scan: Scan, depth: int, cwd: str | None) -> str | None:
    """1 つのコマンドを見る。後ろのコマンドの cwd (cd・pushd で変わる) を返す"""
    i = 0
    while i < len(argv) and (ASSIGNMENT.match(argv[i]) or argv[i] in KEYWORDS):
        i += 1
    if i >= len(argv):
        return cwd
    program = _basename(argv[i])
    args = argv[i + 1 :]
    if program in ("cd", "pushd"):
        return _cd(cwd, args)
    if program == "popd":
        return None
    inner: list[str] | None = None
    script: str | None = None
    if program == "gh":
        _scan_gh(args, scan, cwd)
    elif program in WRAPPER_OPTIONS:
        inner = _wrapped(program, args)
    elif program in ("op", "mise"):  # op run … -- <コマンド>・mise exec … -- <コマンド>
        inner = _after(args, ("--",))
    elif program == "nix":  # nix develop … -c <コマンド>
        inner = _after(args, ("-c", "--command"))
    elif program == "nix-shell":  # nix-shell --run '<script>'
        rest = _after(args, ("--run", "--command"))
        script = rest[0] if rest else None
    elif program == "direnv" and args[:1] == ["exec"]:
        inner = args[2:]
    elif program in SHELLS:
        script = _shell_script(args)
    elif program in POWERSHELLS:
        rest = _after(args, ("-command", "-c"))
        script = " ".join(rest) if rest is not None else None
    elif program == "cmd":
        rest = _after(args, ("/c", "/k"))
        script = " ".join(rest) if rest is not None else None
    elif program == "eval":
        script = " ".join(args)
    if inner:
        _scan_argv(inner, scan, depth, cwd)
    if script is not None:
        _scan_text(script, scan, depth + 1, cwd)
    return cwd


def _scan_text(text: str, scan: Scan, depth: int, cwd: str | None) -> None:
    if depth > MAX_DEPTH:
        return
    cleaned, bodies = _clean(text)
    saved: list[str | None] = []
    for item in _lex(cleaned, bodies):
        if item == "(":
            saved.append(cwd)  # サブシェルの中の cd は外に漏らさない
        elif item == ")":
            if saved:
                cwd = saved.pop()
        else:
            for sub in item.subs:
                _scan_text(sub, scan, depth + 1, cwd)
            _scan_skip(item.words, scan)
            cwd = _scan_argv(item.words, scan, depth, cwd)


def scan_commands(commands: list, cwd: str | None = None) -> Scan:
    """コマンド (文字列か argv の list) の並びを見て、止める候補の gh pr と REF_REVIEW_SKIP を集める"""
    scan = Scan()
    for command in commands:
        if isinstance(command, list):
            _scan_skip(command, scan)
            _scan_argv(command, scan, 0, cwd)
        else:
            _scan_text(command, scan, 0, cwd)
    return scan


################
# hook の入出力 #
################


def _commands_from_payload(payload: object, agent: str) -> tuple[list, str]:
    """hook の入力から (コマンドの並び, cwd) を取り出す。コマンドは文字列か argv の list"""
    if not isinstance(payload, dict):
        return [], ""
    cwd = payload.get("cwd") if isinstance(payload.get("cwd"), str) else ""
    if agent == "agy":
        call = payload.get("toolCall")
        if not isinstance(call, dict) or call.get("name") not in SHELL_TOOLS["agy"]:
            return [], cwd
        args = call.get("args") if isinstance(call.get("args"), dict) else {}
        if isinstance(args.get("Cwd"), str) and args["Cwd"]:
            cwd = args["Cwd"]
        command = args.get("CommandLine")
    else:
        tool_input = payload.get("tool_input")
        if not isinstance(tool_input, dict):
            return [], cwd
        if agent == "codex":
            if payload.get("tool_name") not in SHELL_TOOLS["codex"]:
                return [], cwd
            workdir = tool_input.get("workdir")
            if isinstance(workdir, str) and workdir:
                cwd = os.path.join(cwd, workdir) if cwd else workdir
            command = tool_input.get("command", tool_input.get("cmd"))
        else:
            command = tool_input.get("command")
    if isinstance(command, str):
        return [command], cwd
    if isinstance(command, list) and all(isinstance(x, str) for x in command):
        return [command], cwd
    return [], cwd


def decide(payload: object, agent: str) -> str | None:
    """止めるなら、そのわけ。通すなら None"""
    commands, cwd = _commands_from_payload(payload, agent)
    if not commands:
        return None
    scan = scan_commands(commands, cwd or os.getcwd())
    if not scan.gated or scan.skip:
        return None
    skill = _skill_name()
    own = _common_dir(_skill_dir())
    ignore_marks = bool(os.environ.get(IGNORE_MARKS_VAR))
    for gated in scan.gated:
        if gated.cwd is None or gated.rev is None:
            continue
        here = Path(gated.cwd)
        common = _common_dir(here)
        if common is None or common != own:
            continue  # git の repo の外か、ほかの repo
        sha = _commit(here, gated.rev)
        if sha is None or (not ignore_marks and _mark_path(common, skill, sha).is_file()):
            continue  # 手元に無い branch か、確かめ終えた commit
        top = _toplevel()
        what = f"今の HEAD ({sha[:12]})" if gated.rev == "HEAD" else f"{gated.rev} ({sha[:12]})"
        skill_md = _relative(_skill_dir() / "SKILL.md", top)
        gate = _relative(Path(__file__).resolve(), top)
        return (
            f"{skill}: {what} は、まだ review の skill {skill} で確かめていません (変えた名前の参照元と、文字で結ばれた所)。"
            f"{skill_md} の手順を流し、最後に印 (python3 {gate} mark) を付けてから打ち直してください。"
            f"確かめの要らない PR (文書だけなど) なら、コマンドの頭に {SKIP_VAR}='<わけ>' を付けて打ってください"
            f" (PowerShell では $env:{SKIP_VAR}='<わけ>'; を前に置く)。"
        )
    return None


def _emit(agent: str, reason: str | None) -> None:
    if agent == "agy":
        out: dict = {"decision": "deny", "reason": reason} if reason else {"decision": "allow"}
    elif reason:
        out = {
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason,
            }
        }
    else:
        return
    sys.stdout.write(json.dumps(out, ensure_ascii=True) + "\n")


def _fail_open(agent: str, message: str) -> int:
    """落ちても止めない: Claude Code には 1 (止めない失敗)、Codex には 0、agy には allow"""
    print(f"pr_gate.py: {message} (止めずに通します)", file=sys.stderr)
    if agent == "agy":
        _emit(agent, None)
    return 1 if agent == "claude" else 0


def run_hook(agent: str) -> int:
    try:
        raw = sys.stdin.buffer.read().decode("utf-8", "replace")
        payload = json.loads(raw) if raw.strip() else {}
        reason = decide(payload, agent)
    except Exception as e:  # 門が落ちても、コマンドは止めない
        return _fail_open(agent, f"確かめられませんでした: {e}")
    _emit(agent, reason)
    return 0


def _hook_main(args: list[str]) -> int:
    """hook の口。引数の誤りも argparse に任せず (終了コード 2 は「止める」になる)、止めずに通す"""
    agent: str | None = "claude"
    i = 0
    while i < len(args):
        if args[i] == "--agent" and i + 1 < len(args):
            agent = args[i + 1]
            i += 2
        elif args[i].startswith("--agent="):
            agent = args[i].split("=", 1)[1]
            i += 1
        else:
            agent = None
            break
    if agent not in AGENTS:
        guess = "agy" if "agy" in args else "codex" if "codex" in args else "claude"
        return _fail_open(guess, f"hook の引数を読めません: {' '.join(args)}")
    return run_hook(agent)


##############
# hook の登録 #
##############


# 登録の command が、python3 が動くかを確かめる呼び出し。何もしない呼び出しが 0 で終わらないホスト (python3 が無い・Windows の
# WindowsApps の stub は Microsoft Store へ誘う文を出して 0 でない値で終わる) では、script を起こさずに黙って通す。stdin は
# hook の入力なので、確かめの呼び出しには読ませない
PYTHON_PROBE = "python3 -c '' </dev/null >/dev/null 2>&1"


def _early_exit(passes: str) -> str:
    """登録の command の頭。hook の入力を i に読み、字だけで gh pr create・new・ready でありえないコマンドは、python3 を起こさずに
    passes で通す。hook はコマンドを流すたびに起きるので、ふつうのコマンドに python3 の起動 2 回 (約 150 ms) を払わせない。

    止めるかは decide が決めるので、ここは広めに拾う (gh の後ろが英数字でない所と、サブコマンドの字があれば渡す)。入力の cwd に入る
    ghq・github は、gh の後ろが英数字なので当たらない。字だけを見るので、g"h" pr create のように引用符で割った綴りは通る。* を 3 つ以上
    書いた型は長い入力で遅くなるので、1 つずつ見る"""
    words = "|".join(f"*{sub}*" for sub in GATED)
    return (
        f"i=$(cat 2>/dev/null); case $i in *gh[!a-zA-Z0-9_]*) ;; *) {passes} ;; esac;"
        f" case $i in {words}) ;; *) {passes} ;; esac; "
    )


def hook_config(agent: str, settings: Path | None = None) -> dict:
    """agent の設定のファイルに足す hook の JSON。script が無い (古い commit に戻った)・python3 が動かない・python が落ちたときも
    止めない形にする。python3 が動かないときは何も出さない (agy は allow だけ)。python が落ちたときは、Claude Code には 1
    (止めない失敗。画面に注意が出る)、Codex には 0、agy には allow を返す。頭で字だけを見て、ふつうのコマンドを先に通す (_early_exit)。

    パスは、Claude Code は project の root (.claude/settings.json の 2 つ上。settings が無ければ git の root)、agy は hook を
    流すディレクトリ (.agents/hooks.json の 1 つ上。settings が無ければ git の root の .agents)、Codex は git の root から数える
    """
    skill = _skill_name()
    script = Path(__file__).resolve()
    allow = shlex.quote('{"decision":"allow"}')
    head = _early_exit(f"echo {allow}; exit 0" if agent == "agy" else "exit 0")
    if agent == "claude":
        base = settings.resolve().parent.parent if settings else _toplevel()
        command = (
            f'{head}f="$CLAUDE_PROJECT_DIR"/{shlex.quote(_relative(script, base))}; [ -f "$f" ] || exit 0;'
            f""" {PYTHON_PROBE} || exit 0; printf '%s' "$i" | python3 "$f" hook --agent claude || exit 1"""
        )
    elif agent == "codex":
        command = (
            f'{head}f="$(git rev-parse --show-toplevel 2>/dev/null)"/{shlex.quote(_relative(script, _toplevel()))};'
            f""" [ -f "$f" ] || exit 0; {PYTHON_PROBE} || exit 0; printf '%s' "$i" | python3 "$f" hook --agent codex || exit 0"""
        )
    else:
        base = settings.resolve().parent if settings else _toplevel() / ".agents"
        command = (
            f"{head}f={shlex.quote(_relative(script, base))}; [ -f \"$f\" ] || {{ echo {allow}; exit 0; }};"
            f" {PYTHON_PROBE} || {{ echo {allow}; exit 0; }};"
            f""" printf '%s' "$i" | python3 "$f" hook --agent agy || echo {allow}"""
        )
    entry = {"matcher": "|".join(SHELL_TOOLS[agent]), "hooks": [{"type": "command", "command": command, "timeout": 30}]}
    if agent == "agy":
        return {skill: {"PreToolUse": [entry]}}
    return {"hooks": {"PreToolUse": [entry]}}


def _is_ours(hook: object, skill: str, agent: str) -> bool:
    """この skill の pr_gate.py を、同じ agent で起こす hook か (ほかの skill の pr_gate.py・ほかの hook は違う)"""
    if not isinstance(hook, dict):
        return False
    command = str(hook.get("command", ""))
    path = re.compile(r"(?:^|[/\"'\s=])" + re.escape(skill) + r"/scripts/pr_gate\.py")
    return bool(path.search(command)) and f"hook --agent {agent}" in command


def _load_settings(path: Path) -> dict:
    if not path.exists():
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8") or "{}")
    except (OSError, ValueError) as e:
        raise GateError(f"{path} を JSON として読めません: {e}") from e
    if not isinstance(data, dict):
        raise GateError(f"{path} の中身が JSON の object ではありません")
    return data


def _registered(data: dict, skill: str, agent: str) -> list[tuple[str, str]]:
    """設定の中の、この skill の hook の (matcher, command)。matcher を書いていなければ空 (全部のツールに当たる)"""
    if agent == "agy":
        events = data.get(skill, {})
        entries = events.get("PreToolUse", []) if isinstance(events, dict) else []
    else:
        hooks = data.get("hooks", {})
        entries = hooks.get("PreToolUse", []) if isinstance(hooks, dict) else []
    found = []
    for entry in entries if isinstance(entries, list) else []:
        matcher = entry.get("matcher") if isinstance(entry, dict) else None
        for hook in entry.get("hooks", []) if isinstance(entry, dict) else []:
            if isinstance(hook, dict) and (agent == "agy" or _is_ours(hook, skill, agent)):
                found.append(("" if matcher is None else str(matcher), str(hook.get("command", ""))))
    return found


def write_hook_config(agent: str, path: Path) -> None:
    """設定のファイルに hook を足す。前に足した同じ skill・agent の hook は差し替え、ほかの hook と設定は残す"""
    skill = _skill_name()
    config = hook_config(agent, path)
    data = _load_settings(path)
    if agent == "agy":
        data[skill] = config[skill]
    else:
        hooks = data.setdefault("hooks", {})
        if not isinstance(hooks, dict):
            raise GateError(f"{path} の hooks が JSON の object ではありません")
        entries = hooks.setdefault("PreToolUse", [])
        if not isinstance(entries, list):
            raise GateError(f"{path} の hooks.PreToolUse が配列ではありません")
        kept = []
        for entry in entries:
            if isinstance(entry, dict) and isinstance(entry.get("hooks"), list) and entry["hooks"]:
                remaining = [h for h in entry["hooks"] if not _is_ours(h, skill, agent)]
                if not remaining:
                    continue  # この skill の hook だけの entry は差し替える
                entry = dict(entry, hooks=remaining)
            kept.append(entry)
        hooks["PreToolUse"] = kept + config["hooks"]["PreToolUse"]
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = path.with_name(f"{path.name}.{os.getpid()}.tmp")
        tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        os.replace(str(tmp), str(path))
    except OSError as e:
        raise GateError(f"{path} に書けません: {e}") from e


def _matches(matcher: str, tool: str) -> bool:
    """hook の matcher がツールの名前に当たるか。Claude Code の文書の決まりを写す (Codex・agy の正規表現の matcher も、
    hook-config の出す形なら同じに当たる): * と空は全部に当たる。英数字・_・-・空白・,・| だけなら、| か , で区切った名前の
    どれかと同じ字 (前後の空白は除く)。ほかは JavaScript の正規表現として、名前のどこかに当てる (Python にしか無い書き方
    ((?P…・先頭の (?i) のような旗・\\A・\\Z) は、JavaScript では読めないか意味が違うので当たらないと数える)"""
    if matcher in ("", "*"):
        return True
    if re.fullmatch(r"[A-Za-z0-9_ ,|-]+", matcher):
        return tool in (part.strip() for part in re.split(r"[|,]", matcher))
    if re.search(r"\(\?P|\(\?[aiLmsux]+\)|\\[AZ]", matcher):
        return False
    try:
        return re.search(matcher, tool) is not None
    except re.error:
        return False


def _payload(agent: str, line: str, project: Path) -> dict:
    """agent が hook に渡す入力の JSON (コマンドを流すツールの呼び出し)"""
    if agent == "agy":
        return {"toolCall": {"name": "run_command", "args": {"CommandLine": line}}, "cwd": str(project)}
    return {"tool_name": "Bash", "tool_input": {"command": line}, "cwd": str(project)}


def _run_registered(command: str, project: Path, env: dict, payload: dict) -> subprocess.CompletedProcess:
    """登録の command を、agent と同じく sh -c で、stdin に hook の入力を渡して流す"""
    return subprocess.run(
        ["sh", "-c", command],
        cwd=str(project),
        env=env,
        input=json.dumps(payload).encode(),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )


def _check_without_python(agent: str, command: str, project: Path, env: dict, payload: dict) -> bool:
    """python3 が動かないホスト (Windows の WindowsApps の stub の形: 何もしない呼び出しも 0 でない値で終わる) で、登録の
    command が gh pr create を黙って通すか (Claude Code・Codex は終了コード 0 で何も出さない。agy は allow だけを出す)。
    PATH の頭に、その形の python3 を置いて流す"""
    with tempfile.TemporaryDirectory() as tmp:
        stub = Path(tmp) / "python3"
        stub.write_text("#!/bin/sh\necho 'python3 stub' >&2\nexit 49\n", encoding="utf-8")
        stub.chmod(0o755)
        path = tmp + os.pathsep + env.get("PATH", os.defpath)
        proc = _run_registered(command, project, dict(env, PATH=path), payload)
    out = proc.stdout.decode("utf-8", "replace").strip()
    err = proc.stderr.decode("utf-8", "replace").strip()
    want = '{"decision":"allow"}' if agent == "agy" else ""
    ok = proc.returncode == 0 and out == want and err == ""
    got = "黙って通す" if ok else f"終了コード {proc.returncode}・出力 {out!r}・エラー {err!r}"
    print(
        f"{'ok' if ok else 'NG'}  python3 が動かないホストで gh pr create -> {got}"
        + ("" if ok else " (ほしいのは、python3 を起こさずに黙って通すこと)")
    )
    return ok


def _check_light(agent: str, command: str, project: Path, env: dict) -> bool:
    """ふつうのコマンドで python3 を起こさず、PR を出すコマンドでは起こすか (登録の頭の _early_exit)。PATH の頭に、呼ばれたら印の
    ファイルを作る python3 を置いて流す。入力の cwd には、gh で始まる字 (ghq・github) が入る"""
    with tempfile.TemporaryDirectory() as tmp:
        called = Path(tmp) / "called"
        stub = Path(tmp) / "python3"
        stub.write_text(f"#!/bin/sh\n: >{shlex.quote(str(called))}\nexit 49\n", encoding="utf-8")
        stub.chmod(0o755)
        env = dict(env, PATH=tmp + os.pathsep + env.get("PATH", os.defpath))
        started = {}
        for line in ("ls", "cat ~/ghq/github.com/o/new.md", "gh pr view 1", "gh pr create"):
            payload = dict(_payload(agent, line, project), cwd="/home/u/ghq/github.com/o/r")
            _run_registered(command, project, env, payload)
            started[line] = called.exists()
            called.unlink(missing_ok=True)
    ok = started == {line: line == "gh pr create" for line in started}
    print(f"{'ok' if ok else 'NG'}  ls などでは python3 を起こさない" + ("" if ok else f" (起こしたか: {started})"))
    return ok


def check_hook(agent: str, settings: Path) -> int:
    """登録の matcher がコマンドを流すツールに当たるかを見て、登録した command を流し、止めるべきものを止め、通すべき
    ものを通すかを確かめる。python3 が動かないホストで黙って通すか・ふつうのコマンドで python3 を起こさないかも確かめる"""
    skill = _skill_name()
    commands = _registered(_load_settings(settings), skill, agent)
    if not commands:
        print(f"{settings} に、{skill} の {agent} の hook が見つかりません (hook-config --write で足す)")
        return 1
    project = settings.resolve().parent if agent == "agy" else settings.resolve().parent.parent
    env = dict(os.environ, CLAUDE_PROJECT_DIR=str(project), **{IGNORE_MARKS_VAR: "1"})
    # 止める側は、登録の頭の字だけの確かめ (_early_exit) が見落とさないように、打ち方を変えて並べる
    cases = (
        ("gh pr create", "deny"),
        ("gh pr new --title x", "deny"),
        ("gh pr ready", "deny"),
        ("GH_DEBUG=1 gh  -R o/r  pr  create", "deny"),
        ("git status && gh pr create", "deny"),
        ("git status; '/usr/bin/gh' pr ready", "deny"),
        ("gh \\\n  pr create", "deny"),
        ("echo x\n\tgh\tpr\tcreate", "deny"),
        ("bash -c 'gh pr create'", "deny"),
        ("$env:GH_DEBUG='1'; gh.exe pr create", "deny"),
        (f"{SKIP_VAR}='確かめ' gh pr create", "allow"),
        ("gh pr view 1", "allow"),
        ("ls", "allow"),
    )
    failed = 0
    for matcher, command in commands:
        missed = [tool for tool in MATCHED_TOOLS[agent] if not _matches(matcher, tool)]
        if missed:
            failed += 1
            print(
                f"NG  matcher {matcher!r} が {', '.join(missed)} に当たりません (hook が起きない。"
                f"hook-config の出す matcher は {'|'.join(SHELL_TOOLS[agent])!r})"
            )
        else:
            print(f"ok  matcher {matcher!r} が {', '.join(MATCHED_TOOLS[agent])} に当たる")
        for line, want in cases:
            proc = _run_registered(command, project, env, _payload(agent, line, project))
            out = proc.stdout.decode("utf-8", "replace").strip()
            if '"deny"' in out:
                got = "deny"
            elif proc.returncode == 0 and (out == "" or '"allow"' in out):
                got = "allow"
            else:
                got = f"落ちた (終了コード {proc.returncode}: {proc.stderr.decode('utf-8', 'replace').strip()})"
            ok = got == want
            failed += not ok
            print(f"{'ok' if ok else 'NG'}  {line!r} -> {got}" + ("" if ok else f" (ほしいのは {want})"))
        failed += not _check_without_python(agent, command, project, env, _payload(agent, "gh pr create", project))
        failed += not _check_light(agent, command, project, env)
    if failed:
        print(f"{skill}: hook が狙いどおりに動きません。登録のパス・python3 を確かめ、hook-config --write で書き直す")
        return 1
    print(f"{skill}: {settings} の hook は狙いどおりに動きます")
    return 0


#########
# 印の口 #
#########


def _here() -> tuple[str, Path, str]:
    """(skill の名前, git の共通ディレクトリ, HEAD)。この skill の repo の中でなければ GateError"""
    skill = _skill_name()
    cwd = Path.cwd()
    common = _common_dir(cwd)
    if common is None:
        raise GateError("git の repo の中で流してください")
    if common != _common_dir(_skill_dir()):
        raise GateError(f"この skill の repo ({_skill_dir()}) の中で流してください")
    head = _commit(cwd, "HEAD")
    if head is None:
        raise GateError("HEAD に commit がありません")
    return skill, common, head


def _prune(directory: Path) -> None:
    limit = time.time() - KEEP_DAYS * 86400
    for path in directory.glob("*.json"):
        try:
            if path.stat().st_mtime < limit:
                path.unlink()
        except OSError:
            pass


def run_mark(note: str) -> int:
    skill, common, head = _here()
    status = _git(Path.cwd(), "status", "--porcelain", "--untracked-files=normal")
    if status is None:
        raise GateError("git status を読めません")
    tracked = [line for line in status.splitlines() if not line.startswith("??")]
    untracked = [line[3:] for line in status.splitlines() if line.startswith("??")]
    if tracked:
        print(
            f"{skill}: commit していない変更があります。commit してから印を付けてください (印は commit に付く):\n"
            + "\n".join(tracked),
            file=sys.stderr,
        )
        return 1
    if untracked:
        print(f"{skill}: 注意: git が追っていない新しいファイルは、印の commit に入っていません: {', '.join(untracked)}", file=sys.stderr)
    path = _mark_path(common, skill, head)
    data = {
        "head": head,
        "skill": skill,
        "reviewed_at": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
        "note": note,
    }
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = path.with_name(f"{path.name}.{os.getpid()}.tmp")
        tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        os.replace(str(tmp), str(path))
    except OSError as e:
        raise GateError(f"印を書けません: {e}") from e
    _prune(path.parent)
    print(f"{skill}: 印を付けました ({head[:12]}): {path}")
    return 0


def run_status() -> int:
    skill, common, head = _here()
    path = _mark_path(common, skill, head)
    if path.is_file():
        print(f"{skill}: 印があります ({head[:12]}): {path}")
        return 0
    print(f"{skill}: 印がありません ({head[:12]})")
    return 1


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(errors="replace")  # type: ignore[union-attr]
        except (AttributeError, ValueError):
            pass
    if args and args[0] == "hook":
        return _hook_main(args[1:])
    parser = argparse.ArgumentParser(description="PR を出す前に、review の skill が今の HEAD を確かめ終えたかを見る門")
    sub = parser.add_subparsers(dest="command")
    sub.add_parser("hook", help="PreToolUse の hook (stdin に hook の JSON)。--agent claude|codex|agy")
    p_config = sub.add_parser("hook-config", help="hook の登録の JSON を出す")
    p_config.add_argument("--agent", choices=AGENTS, required=True)
    p_config.add_argument("--write", type=Path, help="この設定のファイルにまとめて書く (ほかの設定は残す)")
    p_check = sub.add_parser("check-hook", help="登録した hook を流して確かめる")
    p_check.add_argument("--agent", choices=AGENTS, required=True)
    p_check.add_argument("--settings", type=Path, required=True, help="hook を登録した設定のファイル")
    p_mark = sub.add_parser("mark", help="今の HEAD に確かめ終えた印を付ける")
    p_mark.add_argument("--note", default="", help="印に残す 1 行 (確かめた結果の要約)")
    sub.add_parser("status", help="今の HEAD に印があるかを出す")
    parsed = parser.parse_args(args)
    try:
        if parsed.command == "hook-config":
            if parsed.write:
                write_hook_config(parsed.agent, parsed.write)
                print(f"{parsed.write} に {parsed.agent} の hook を書きました")
            else:
                print(json.dumps(hook_config(parsed.agent), ensure_ascii=False, indent=2))
            return 0
        if parsed.command == "check-hook":
            return check_hook(parsed.agent, parsed.settings)
        if parsed.command == "mark":
            return run_mark(parsed.note)
        if parsed.command == "status":
            return run_status()
    except GateError as e:
        print(f"pr_gate.py: {e}", file=sys.stderr)
        return 2
    parser.print_help(sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
