#!/usr/bin/env python3
"""<name>.LINT.IfChange / <name>.LINT.ThenChange の印を確かめる。python3 (3.8 以降) の標準ライブラリだけで動く。

    python3 check_ifchange.py [--name <name>] [--list]
        印の書き方を確かめる。見るのは作業ツリーの、git が追うファイルと、追っていない新しいファイル (.gitignore で外したものは
        除く)。--list は印の塊を並べる
    python3 check_ifchange.py --base <rev> [--name <name>]
        それに加えて、<rev> と HEAD の分かれ目 (merge-base) と HEAD を比べ、印の塊の中を変えたのに ThenChange の相手の塊を
        変えていないものを探す。CI が PR で流す (<rev> は PR の base。例: origin/main)

repo の中のどこで流してもよい (repo の root から見る)。印の形 (行の頭のコメントに印だけを書く。md・html は <!-- … -->):

    // <name>.LINT.IfChange(<塊の名前>)
    … ほかの所と揃えて変える行 …
    // <name>.LINT.ThenChange(<repo の root からのパス>:<塊の名前>, …)

- <name> は下の NAME で決める (空なら、この script を置いた skill のディレクトリの名前)。検査は <name> の付いた印だけを数え、
  ほかの名前の印・頭の名前の無い LINT.IfChange は見ない。決まりを説明する文書や例では <name> を置き字のまま書く (本当の名前を
  書くと印として数え、印の形でなければ落とす)
- 塊には必ず名前を付け、1 つのファイルの中で重ねない。塊は入れ子にしない。組の塊は互いを ThenChange で指し、自分は指さない
- 塊の中 (IfChange と ThenChange の間の行) を変えたら、ThenChange の相手の塊 (印の行も含む) も同じ PR で変える。片方だけで
  よいわけがあれば、commit の message の行の頭に NO_IFTTT=<わけ> を書く (片方だけの変更の検査を飛ばし、飛ばしたものとわけを出す)
- 比べるのは塊の中身の字。印の行だけの変更 (印を足す・相手を足す・名前を直す・印の行を動かして塊を広げる狭める)・塊をファイルの
  中で動かしただけ、は中を変えたと数えない。相手の塊を消したなら、相手は変えたものと数える

終了コード: 0 = 通る、1 = 直すところがある、2 = 使い方の誤り・git やファイルを読めない
"""

from __future__ import annotations

import argparse
import dataclasses
import os
import posixpath
import re
import subprocess
import sys
from pathlib import Path

# 印の頭の名前。空なら、この script を置いた skill のディレクトリ (<skills>/<skill>/scripts/ の <skill>) の名前を使う。
# repo の中で 1 か所だけ、ここで決める
NAME = "dotfiles-ref"

# 印を書いてよい行の頭のコメント (始まり, 終わり)。その repo の言語に合わせて足し引きする。終わりのあるものは同じ行で閉じる
COMMENT_STYLES = (
    ("<!--", "-->"),
    ("/*", "*/"),
    ("//", ""),
    ("--", ""),
    ("#", ""),
    (";", ""),
)

NAME_RE = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_.-]*")
BLOCK_RE = re.compile(r"[^\s(),:]+")
NO_IFTTT_RE = re.compile(r"^NO_IFTTT=(\S.*)$", re.MULTILINE)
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


class UsageError(Exception):
    """使い方の誤り・git やファイルを読めない (終了コード 2)"""


class MarkerError(Exception):
    """印の形の誤り"""


@dataclasses.dataclass
class Block:
    path: str
    name: str
    start: int  # IfChange の行 (1 から)
    end: int  # ThenChange の行
    targets: list  # [(パス, 塊の名前)]
    lines: list  # ファイルの全部の行 (中身を比べるのに使う)

    def body(self) -> list:
        """IfChange と ThenChange の間の行"""
        return self.lines[self.start : self.end - 1]

    def whole(self) -> list:
        """IfChange から ThenChange までの行 (印の行も含む)"""
        return self.lines[self.start - 1 : self.end]


#######
# git #
#######


def _run_git(root: Path, args: list[str], ok_codes: tuple[int, ...] = (0,)) -> bytes | None:
    env = {k: v for k, v in os.environ.items() if k not in GIT_REPO_ENV}
    env.update(GIT_OPTIONAL_LOCKS="0", GIT_LITERAL_PATHSPECS="1")
    try:
        proc = subprocess.run(
            ["git", "-c", "color.ui=never", "-c", "core.quotePath=false", "-C", str(root), *args],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
        )
    except FileNotFoundError as e:
        raise UsageError("git が見つかりません") from e
    if proc.returncode not in ok_codes:
        return None
    return proc.stdout


def _git(root: Path, *args: str) -> str:
    out = _run_git(root, list(args))
    if out is None:
        raise UsageError(f"git {' '.join(args)} が落ちました")
    return out.decode("utf-8", "replace").strip()


def _git_paths(root: Path, *args: str, ok_codes: tuple[int, ...] = (0,)) -> list[str]:
    """-z で NUL 区切りに出させた git のパスの並び"""
    out = _run_git(root, list(args), ok_codes)
    if out is None:
        raise UsageError(f"git {' '.join(args)} が落ちました")
    return [os.fsdecode(p) for p in out.split(b"\0") if p]


def _marked_paths(root: Path, needle: str, rev: str | None = None) -> list[str]:
    """印の頭の名前を含むファイル (rev が無ければ作業ツリーの、追っていない新しいファイルも)。色は付けさせない"""
    args = ["grep", "-l", "-z", "-F", "--no-color", "-e", needle]
    if rev is None:
        return _git_paths(root, *args, "--untracked", ok_codes=(0, 1))
    prefix = f"{rev}:"
    return [p[len(prefix) :] for p in _git_paths(root, *args, rev, ok_codes=(0, 1)) if p.startswith(prefix)]


def _decode(data: bytes) -> list[str] | None:
    """ファイルの中身を行に分ける (git と同じく \\n だけで分ける)。中身が NUL を含む (binary) なら None"""
    if b"\0" in data[:8000]:
        return None
    text = data.decode("utf-8", "replace")
    if text.startswith("﻿"):  # BOM 付きのファイルの 1 行目も印として読む
        text = text[1:]
    return [line[:-1] if line.endswith("\r") else line for line in text.split("\n")]


######
# 印 #
######


def _styles() -> str:
    return "・".join(f"{start} … {end}" if end else start for start, end in COMMENT_STYLES)


def _needle_re(name: str) -> re.Pattern:
    """印の頭の名前に .LINT. が続く所。ほかの名前の一部 (err.LINT.・x-name.LINT.) は数えず、コメントの開きに続くもの
    (<!--name.LINT.・--name.LINT.) は数える"""
    return re.compile(r"(?<![A-Za-z0-9_])(?<![A-Za-z0-9_][.-])" + re.escape(name) + r"\.LINT\.")


def parse_line(line: str, name: str) -> tuple[str, str] | None:
    """印の行なら (IfChange か ThenChange, 括弧の中)。<name>.LINT. を含まない行は None。含むのに印の形でなければ MarkerError"""
    if not _needle_re(name).search(line):
        return None
    text = line.strip()
    for start, end in COMMENT_STYLES:
        if not text.startswith(start):
            continue
        body = text[len(start) :]
        if end:
            body = body.rstrip()
            if not body.endswith(end):
                raise MarkerError(f"コメント {start} … {end} は印と同じ行で閉じます")
            body = body[: -len(end)]
        m = re.fullmatch(re.escape(name) + r"\.LINT\.(IfChange|ThenChange)\((.*)\)", body.strip())
        if m:
            return m.group(1), m.group(2)
        break
    raise MarkerError(
        f"{name}.LINT. は、行の頭のコメント ({_styles()}) に印だけを書きます"
        " (IfChange(<塊の名前>) か ThenChange(<パス>:<塊の名前>, …)。決まりを説明する文や例では、頭の名前を <name> の置き字で書く)"
    )


def _normalize(path: str) -> str | None:
    if not path or "\\" in path or path.startswith("/"):
        return None
    norm = posixpath.normpath(path)
    if norm in (".", "..") or norm.startswith("../"):
        return None
    return norm


def _parse_targets(args: str) -> tuple[list, list]:
    targets = []
    errors = []
    items = [item.strip() for item in args.split(",")]
    if not any(items):
        return [], ["ThenChange(<パス>:<塊の名前>, …) に相手を書きます"]
    for item in items:
        path, sep, block = item.rpartition(":")
        if not sep or not path or not BLOCK_RE.fullmatch(block):
            errors.append(f"ThenChange の相手 '{item}' は <パス>:<塊の名前> の形で書きます (塊の名前は必ず付ける)")
            continue
        norm = _normalize(path)
        if norm is None:
            errors.append(f"ThenChange の相手のパス '{path}' は、repo の root からの相対パスを / で区切って書きます")
            continue
        targets.append((norm, block))
    return targets, errors


def parse_blocks(path: str, lines: list, name: str) -> tuple[list, list]:
    """(塊の並び, 直すところの並び)"""
    blocks = []
    problems = []
    open_name: str | None = None
    open_line = 0
    is_open = False
    seen: dict = {}
    for lineno, line in enumerate(lines, 1):
        try:
            marker = parse_line(line, name)
        except MarkerError as e:
            problems.append(f"{path}:{lineno}: {e}")
            continue
        if marker is None:
            continue
        kind, args = marker
        if kind == "IfChange":
            if is_open:
                problems.append(
                    f"{path}:{lineno}: 塊は入れ子にしません ({open_line} 行目の IfChange を ThenChange で閉じていない)"
                )
            block = args.strip()
            is_open = True
            open_line = lineno
            open_name = None
            if not BLOCK_RE.fullmatch(block):
                problems.append(
                    f"{path}:{lineno}: IfChange(<塊の名前>) には名前を付けます (空白・括弧・, ・: を含まない)"
                )
            elif block in seen:
                problems.append(f"{path}:{lineno}: 塊の名前 {block} は、同じファイルの {seen[block]} 行目でも使っています")
            else:
                seen[block] = lineno
                open_name = block
            continue
        if not is_open:
            problems.append(f"{path}:{lineno}: ThenChange の前に、対になる IfChange(<塊の名前>) がありません")
            continue
        is_open = False
        targets, errors = _parse_targets(args)
        problems.extend(f"{path}:{lineno}: {e}" for e in errors)
        if open_name is None:
            continue
        if (path, open_name) in targets:
            problems.append(f"{path}:{lineno}: ThenChange の相手に、自分の塊 ({path}:{open_name}) を書きません")
            targets = [t for t in targets if t != (path, open_name)]
        blocks.append(Block(path, open_name, open_line, lineno, targets, lines))
    if is_open:
        problems.append(f"{path}:{open_line}: IfChange を ThenChange(…) で閉じていません")
    return blocks, problems


########
# 検査 #
########


def lint(root: Path, name: str) -> tuple[dict, list]:
    """作業ツリーの印を確かめる。(パスごとの塊, 直すところ)"""
    files = set(_git_paths(root, "ls-files", "-z", "--cached", "--others", "--exclude-standard"))
    blocks_by_path: dict = {}
    problems: list = []
    for path in sorted(_marked_paths(root, f"{name}.LINT.")):
        full = root / path
        if not full.is_file():
            continue
        try:
            lines = _decode(full.read_bytes())
        except OSError as e:
            raise UsageError(f"{path} を読めません: {e}") from e
        if lines is None:
            continue
        blocks, found = parse_blocks(path, lines, name)
        if blocks or found:  # git grep は名前を字で探すので、ほかの名前の一部 (err.LINT. など) にも当たる
            blocks_by_path[path] = blocks
        problems.extend(found)
    for path in sorted(blocks_by_path):
        for block in blocks_by_path[path]:
            for target_path, target_name in block.targets:
                target = next((b for b in blocks_by_path.get(target_path, []) if b.name == target_name), None)
                if target_path not in files or not (root / target_path).is_file():
                    problems.append(f"{path}:{block.end}: ThenChange の相手 {target_path} がありません")
                elif target is None:
                    problems.append(
                        f"{path}:{block.end}: ThenChange の相手 {target_path} に IfChange({target_name}) がありません"
                    )
                elif (path, block.name) not in target.targets:
                    problems.append(
                        f"{path}:{block.end}: 相手 {target_path}:{target_name} の ThenChange に {path}:{block.name} がありません"
                        " (組の塊は互いを指す)"
                    )
    return blocks_by_path, problems


class _Rev:
    """ある commit の、パスごとの行と塊 (読んだものを覚える)"""

    def __init__(self, root: Path, rev: str, name: str) -> None:
        self.root = root
        self.rev = rev
        self.name = name
        self.marked = set(_marked_paths(root, f"{name}.LINT.", rev))
        self.texts: dict = {}
        self.cache: dict = {}

    def lines(self, path: str) -> list | None:
        if path not in self.texts:
            out = _run_git(self.root, ["cat-file", "blob", f"{self.rev}:{path}"])
            self.texts[path] = None if out is None else _decode(out)
        return self.texts[path]

    def blocks(self, path: str) -> dict:
        if path not in self.cache:
            lines = self.lines(path) if path in self.marked else None
            found = parse_blocks(path, lines, self.name)[0] if lines is not None else []
            self.cache[path] = {b.name: b for b in found}
        return self.cache[path]


def _contains(lines: list | None, part: list, name: str) -> bool:
    """part が、印の行を除いた lines の中に、続いた行として在るか (印の行を動かしただけなら在る)"""
    if lines is None:
        return False
    needle = _needle_re(name)
    rest = [line for line in lines if not needle.search(line)]
    return ("\n" + "\n".join(part) + "\n") in ("\n" + "\n".join(rest) + "\n")


def diff_check(root: Path, name: str, base_ref: str) -> tuple[list, list, str, int]:
    """(直すところ, NO_IFTTT のわけ, 分かれ目の commit, 中を変えた塊の数)"""
    base_out = _run_git(root, ["merge-base", base_ref, "HEAD"])
    if base_out is None:
        raise UsageError(f"{base_ref} と HEAD の分かれ目 (merge-base) が見つかりません (CI なら fetch-depth: 0 で取る)")
    base = base_out.decode().strip()
    head_sha = _git(root, "rev-parse", "HEAD")
    reasons = NO_IFTTT_RE.findall(_git(root, "log", "--format=%B", f"{base}..{head_sha}"))
    changed = set(_git_paths(root, "diff", "--name-only", "-z", "--no-renames", base, head_sha))
    head = _Rev(root, head_sha, name)
    old = _Rev(root, base, name)

    # 中を変えた塊: (パス, 名前) -> (印の行, ThenChange の相手)
    triggers: dict = {}
    for path in sorted(changed):
        now, before = head.blocks(path), old.blocks(path)
        for block_name in sorted(set(now) | set(before)):
            h, b = now.get(block_name), before.get(block_name)
            if h is not None and b is not None:
                # 中身が違っても、互いの中身が相手の版のファイルに続いた行として在れば、印の行を動かしただけ (塊を広げた・狭めた)
                changed_body = h.body() != b.body() and not (
                    _contains(old.lines(path), h.body(), name) and _contains(head.lines(path), b.body(), name)
                )
            elif h is not None:  # 足した塊: 中身が前のファイルに無ければ、中を足した
                changed_body = bool(h.body()) and not _contains(old.lines(path), h.body(), name)
            else:  # 消した塊: 中身が今のファイルに無ければ、中を消した
                changed_body = bool(b.body()) and not _contains(head.lines(path), b.body(), name)
            if not changed_body:
                continue
            line = f"{h.start}" if h is not None else f"{b.start} (消した塊)"
            targets = set(h.targets if h is not None else []) | set(b.targets if b is not None else [])
            triggers[(path, block_name)] = (line, targets)

    def touched(path: str, block_name: str) -> bool:
        now = head.blocks(path).get(block_name)
        if now is None:
            return True  # 相手の塊が HEAD に無い (消した・名前を変えた)。指したままの印は lint が見る
        if path not in changed:
            return False
        before = old.blocks(path).get(block_name)
        return before is None or now.whole() != before.whole()

    problems = []
    for (path, block_name), (line, targets) in sorted(triggers.items()):
        for target_path, target_name in sorted(targets):
            if (target_path, target_name) == (path, block_name) or touched(target_path, target_name):
                continue
            problems.append(
                f"{path}:{line}: IfChange({block_name}) の中を変えたのに、ThenChange の相手 {target_path} の"
                f" IfChange({target_name}) を変えていません (同じ PR で揃えるか、わけがあれば commit の message の行の頭に"
                " NO_IFTTT=<わけ>)"
            )
    return problems, reasons, base, len(triggers)


#######
# 口 #
#######


def _default_name() -> str | None:
    skill_dir = Path(__file__).resolve().parent.parent
    if (skill_dir / "SKILL.md").is_file():
        return skill_dir.name
    return None


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(errors="replace")  # type: ignore[union-attr]
        except (AttributeError, ValueError):
            pass
    parser = argparse.ArgumentParser(description="<name>.LINT.IfChange / ThenChange の印を確かめる")
    parser.add_argument("--base", help="PR の base (例: origin/main)。分かれ目と HEAD を比べ、片方だけの変更を探す")
    parser.add_argument("--name", help="印の頭の名前 (既定: NAME か、skill のディレクトリの名前)")
    parser.add_argument("--list", action="store_true", help="印の塊を並べる")
    args = parser.parse_args(argv)
    try:
        if args.base is not None and not args.base.strip():
            raise UsageError("--base が空です (シェルの変数が空のまま渡っていないか。例: --base origin/main)")
        name = args.name or NAME or _default_name()
        if not name:
            raise UsageError(
                "印の頭の名前が決まりません。この script の NAME に書くか、<skills>/<skill>/scripts/ に置きます"
            )
        if not NAME_RE.fullmatch(name):
            raise UsageError(f"印の頭の名前 '{name}' は英数字・_・.・- で書きます")
        top = _run_git(Path.cwd(), ["rev-parse", "--show-toplevel"])
        if top is None:
            raise UsageError("git の repo の中で流してください")
        root = Path(top.decode("utf-8", "replace").strip())
        blocks_by_path, problems = lint(root, name)
        count = sum(len(b) for b in blocks_by_path.values())
        print(f"check_ifchange: 頭の名前 {name}・印のあるファイル {len(blocks_by_path)}・塊 {count}")
        if args.list:
            for path in sorted(blocks_by_path):
                for block in blocks_by_path[path]:
                    targets = ", ".join(f"{p}:{b}" for p, b in block.targets)
                    print(f"  {path}:{block.start}: IfChange({block.name}) -> {targets}")
        if args.base is not None:
            diff_problems, reasons, base, changed = diff_check(root, name, args.base.strip())
            print(f"check_ifchange: {base[:12]}..HEAD で中を変えた塊 {changed}")
            if diff_problems and reasons:
                for reason in reasons:
                    print(f"check_ifchange: NO_IFTTT で片方だけの変更の検査を飛ばす: {reason}")
                for problem in diff_problems:
                    print(f"  (飛ばした) {problem}")
            else:
                problems.extend(diff_problems)
    except UsageError as e:
        print(f"check_ifchange: {e}", file=sys.stderr)
        return 2
    except OSError as e:
        print(f"check_ifchange: 読めません: {e}", file=sys.stderr)
        return 2
    if problems:
        for problem in problems:
            print(f"!! {problem}", file=sys.stderr)
        print(f"check_ifchange: 直すところが {len(problems)} 件あります", file=sys.stderr)
        return 1
    print("check_ifchange: 通る")
    return 0


if __name__ == "__main__":
    sys.exit(main())
