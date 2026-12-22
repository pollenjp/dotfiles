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

<!-- @agent: claude -->
- ユーザーが `/pjp-dotfiles-apply-single` と打ったときだけ動く (`disable-model-invocation: true`。Claude は自分の判断で呼べない)。
<!-- @elif-agent: agy -->
- ユーザーが `/pjp-dotfiles-apply-single` と名指ししたときだけ動く (agy には自分では呼ばない設定が無いので、自分の判断では使わない)。
<!-- @elif-agent: codex -->
- ユーザーが `$pjp-dotfiles-apply-single` と名指ししたときだけ動く (`agents/openai.yaml` の設定で、暗黙には呼ばない)。
<!-- @end -->
  呼ばれたら**事前確認なしで流す** (打ったことが実行の指示。対象を聞くのは、引数で渡されなかったときだけ)
- ハブの通常ルール (「ハブから dotfiles runner は打たない」) の例外として、この skill ではローカルの Windows runner も打ってよい
- 1 台ぶんの手順 (OS の判定・適用のコマンド・回線が切れても続くように流して待つ・ログを拾う・状態と備考を決める) は、
  skill `pjp-dotfiles-apply-all` の `references/run-one.md` に従う。この skill には写さない (同じ手順を 2 か所に持たない)。
  そのファイルは、この skill の配り先の隣 (`pjp-dotfiles-apply-all` の skill のディレクトリの `references/`) にある
- 適用の後にローカル flake が古い雛形のままだと分かったときの移し方も、同じ `references/` の `local-flake-migrate.md`

## 手順

### 1. 対象の 1 台を決める

`hc` が見つからない・打てないときは、候補を `local` だけにする (引数に `local` 以外が渡されたら、`hc` が無いので流せないと
伝えて止まる)。

`hc` が使えるときは `hc machine ls --json` を打ち、`machines` の配列 (各要素の `name` と `state`) を読む。

**引数がある** (`/pjp-dotfiles-apply-single <machine>`):

- `local` (この PC) なら、この PC に流す
- `hc machine ls` の `name` に一致すれば、そのマシンにする
  - `state == "connected"` なら流す
  - ほか (`disconnected`・`needs_login`・`unreachable` など) なら流さず、下の 3. の表に状態を「スキップ」として 1 行で出して止まる
    (備考に state と、あれば `why`、つなぎ直す手 (`hc machine ls` で確かめる・ログインし直す) を書く)
- どちらでもなければ流さず、`hc machine ls` の名前と state の一覧と `local` を出して止まる (打ち間違いかもしれないので、
  近い名前があれば添える)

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

決めた 1 台に、skill `pjp-dotfiles-apply-all` の `references/run-one.md` の手順で流す (OS の判定から状態と備考を決めるまで)。

- 1 台なので並列にはしない。終わるまで待ち切る

### 3. 結果を報告する

`pjp-dotfiles-apply-all` の SKILL.md が全マシンの結果を報告する表と同じ列の表で、この 1 台を 1 行で報告する (列はここに
写さない)。状態の判定と、備考・要手動対応に拾う事項も `run-one.md` に従う。
