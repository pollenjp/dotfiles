---
name: pjp-dotfiles-apply-single
description: >-
  dotfiles の最新化 (--self-update) と適用を 1 台のマシン (この PC か hc でつながっているマシンの 1 つ。
  立てたばかりのマシンなど) にだけ流す。setup や Windows の runner を流す重い操作なので、自動起動しない。
  <!-- @agent: claude agy -->
  `/pjp-dotfiles-apply-single` と明示的に呼ばれたときだけ読む。全マシンにまとめて流すのは pjp-dotfiles-apply-all。
  <!-- @elif-agent: codex -->
  `$pjp-dotfiles-apply-single` と明示的に呼ばれたときだけ読む。全マシンにまとめて流すのは pjp-dotfiles-apply-all。
  <!-- @end -->
  <!-- @agent: agy -->
  自分の判断では使わず、ユーザーが名指ししたときだけ使う。
  <!-- @end -->
disable-model-invocation: true
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-apply-single

この PC (`local`) か、`hc machine ls` のマシンのうち 1 台に、dotfiles の最新化 (`--self-update`) と適用を流し、結果を
1 行の表で報告する。全マシンに並列で流すのは `/pjp-dotfiles-apply-all` (これも明示呼び出し専用)。

<!-- @agent: agy -->
- ユーザーが `/pjp-dotfiles-apply-single` と名指ししたときだけ動く (agy には自分では呼ばない設定が無いので、自分の判断では使わない)
<!-- @end -->
- 呼ばれたら**事前確認なしで流す** (打ったことが実行の指示。対象を聞くのは、引数で渡されなかったときだけ)
- ハブの通常ルール (「ハブから dotfiles runner は打たない」) の例外として、ローカルの Windows runner も打ってよい
- 1 台ぶんの手順は、この skill の配り先の隣にある `pjp-dotfiles-apply-all` の `references/run-one.md`。適用の後にローカル flake が古い
  雛形のままだと分かったときの移し方は、同じ `references/` の `local-flake-migrate.md`

## 手順

### 1. 対象の 1 台を決める

`hc machine ls --json` の `machines` (各要素の `name` と `state`) を読む。`hc` が見つからない・打てないときは、候補を `local` だけにする
(引数に `local` 以外が渡されたら、`hc` が無いので流せないと伝えて止まる)。

**引数がある** (`/pjp-dotfiles-apply-single <machine>`):

- `local` (この PC) か、`name` に一致して `state == "connected"` なら流す
- 一致しても `connected` でなければ (`disconnected`・`needs_login`・`unreachable` など) 流さず、下の 3. の表に状態を「スキップ」として
  1 行で出して止まる (備考に state と、あれば `why`、つなぎ直す手 (`hc machine ls` で確かめる・ログインし直す) を書く)
- どちらでもなければ流さず、`hc machine ls` の名前と state の一覧と `local` を出して止まる (近い名前があれば添える)

**引数が無い**:

<!-- @agent: claude -->
AskUserQuestion で、流す 1 台を聞く (multiSelect にしない)。
<!-- @else -->
ユーザーに選択肢を示し、流す 1 台を聞いてから進める。
<!-- @end -->

- 選択肢は 4 つまで。並びは `connected` のマシン → `local` → `connected` でないマシン
  - 各選択肢の label はマシンの名前 (`local` は「この PC (local)」)、description に state を書く (`connected` でないものは
    「<state>。選んでも流さずに状態を出して止まる」)
  - 4 つに収まらないときは `connected` を優先して入れ、`local` は必ず入れる。入らなかったマシンは、問いの文に名前と state を
    並べ、「Other で名前を打てる」と添える
- 答え (Other で打たれた名前も) は、上の「引数がある」と同じに扱う

### 2. 流す

決めた 1 台に `run-one.md` の手順で流し (OS の判定から状態と備考を決めるまで)、終わるまで待ち切る。

### 3. 結果を報告する

`run-one.md` の頭にある 5 つの列の表で、この 1 台を 1 行で報告する (列や手順をここに写さない)。
