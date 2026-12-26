---
name: pjp-dotfiles-apply-single
description: >-
  dotfiles の最新化・version 差分と migration 確認・適用を 1 台のマシン (この PC か hc でつながっているマシンの 1 つ。
  立てたばかりのマシンなど) にだけ 4 段階で流す。setup や Windows の runner を流す重い操作なので、ユーザーが名指ししたときだけ使う。全マシンにまとめて流すのは
  pjp-dotfiles-apply-all
disable-model-invocation: true
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-apply-single

この PC (`local`) か、`hc machine ls` のマシンのうち 1 台に、dotfiles の最新化 (`--self-update`)・未適用 migration と `CHANGELOG.md` 差分の確認・適用を 4 段階で流し、結果を 1 行の表と要手動対応で報告する。全マシンに並列で流すのは `/pjp-dotfiles-apply-all` (これも明示呼び出し専用)。

- ユーザーが名指ししたとき (`/pjp-dotfiles-apply-single`。Codex は `$pjp-dotfiles-apply-single`) だけ動く。自分の判断では使わない
- 呼ばれたら**事前確認なしで開始する** (打ったことが実行の指示。対象を聞くのは、引数で渡されなかったときだけ。ただし `confirm` の migration は実行前に差分・コマンドを確認する)
- ハブの通常ルール (「ハブから dotfiles runner は打たない」) の例外として、ローカルの Windows runner も打ってよい
- 4 段階フローと 1 台ぶんの手順は、この skill の配り先の隣にある `pjp-dotfiles-apply-all` の `references/migrations.md` と `references/run-one.md`。適用の後にローカル flake が古い雛形のままだと分かったときの移し方は、同じ `references/` の `local-flake-migrate.md`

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

### 2. 4 段階フローで流す

決めた 1 台に `migrations.md` と `run-one.md` の手順で流す (1. OS 判定・pull 前状態読取・`--self-update` のみ・`dotfiles-migrations plan` → 2. `pre-apply` migration → 3. 通常 apply → 4. `post-apply` migration・`applied.json` 記録)。終わるまで待ち切る。

### 3. 結果を報告する

`run-one.md` の頭にある 6 つの列の表で、この 1 台を 1 行で報告し、未実行の `manual` migration 一覧と `CHANGELOG.md`「反映のときにすること」の要点を添える (列や手順をここに写さない)。
