---
name: pjp-dotfiles-apply-all
description: >-
  この PC と hc でつながっている全マシンに、dotfiles の最新化 (--self-update) と適用を
  まとめて並列実行する。全マシンに setup と Windows の runner を流す重い操作なので、自動起動しない。
  <!-- @agent: claude agy -->
  `/pjp-dotfiles-apply-all` と明示的に呼ばれたときだけ読む。
  <!-- @elif-agent: codex -->
  `$pjp-dotfiles-apply-all` と明示的に呼ばれたときだけ読む。
  <!-- @end -->
  <!-- @agent: agy -->
  自分の判断では使わず、ユーザーが名指ししたときだけ使う。
  <!-- @end -->
disable-model-invocation: true
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-apply-all

この PC (ローカル) と `hc machine ls` で `state == "connected"` の全マシンに対し、dotfiles の最新化 (`--self-update`) と適用を並列実行し、最後に結果サマリ表を報告する。

<!-- @agent: claude -->
- ユーザーが `/pjp-dotfiles-apply-all` と打ったときだけ動く (`disable-model-invocation: true`。Claude は自分の判断で呼べない)。
<!-- @elif-agent: agy -->
- ユーザーが `/pjp-dotfiles-apply-all` と名指ししたときだけ動く (agy には自分では呼ばない設定が無いので、自分の判断では使わない)。
<!-- @elif-agent: codex -->
- ユーザーが `$pjp-dotfiles-apply-all` と名指ししたときだけ動く (`agents/openai.yaml` の設定で、暗黙には呼ばない)。
<!-- @end -->
  呼ばれたら**事前確認なしで実行する** (打ったことが実行の指示)
- ハブの通常ルール（「ハブから dotfiles runner は打たない」）の例外として、この skill ではローカルの Windows runner を含め実行してよい
- 1 台だけに流すなら `/pjp-dotfiles-apply-single <machine>` (これも明示呼び出し専用。自分からは呼ばず、ユーザーに打ってもらう)

1 台ぶんの手順 (OS の判定・適用・待つ・ログを拾う・状態と備考を決める) は `references/run-one.md` にある。この skill は対象を並べ、
台ごとにその手順を並列に回し、表にまとめる。

適用の後にローカル flake (`~/dotfiles/flake.nix`) が古い雛形のままだと分かったとき (setup が「前の雛形から作られています」と出す・
switch が「option が無い」で落ちる) に、値を引き継いで今の雛形へ移す手順と判断は `references/local-flake-migrate.md`。setup の知らせも
このファイルのパスを指す。

## 手順

### 1. 対象を並べる

- 対象はローカル PC と、`hc` の接続先のうち `state == "connected"` のもの
- `hc` が見つからない・実行できない場合は、接続先を「スキップ (`hc` 未導入)」として扱い、ローカル PC だけに流す
- `hc` が使える場合は `hc machine ls --json` を実行し、`machines` 配列を読む
- `state != "connected"`（`disconnected`・`needs_login`・`unreachable` 等）のマシンは流さず、状態名とともに「スキップ」として結果表に載せる

### 2. 台ごとに `references/run-one.md` を並列に回す

- ローカル PC と `connected` な全マシンに、`references/run-one.md` の手順 (OS の判定 → 流す → 状態と備考を決める) を**並列**に回し、全台の完了を待つ
  - OS の判定は並列の tool 呼び出しで一度に打つ
  - Linux / WSL / macOS の `hc` の接続先は `detached-apply.sh` を台ごとに裏で起こす (最大 30 分待つ)。Windows の `hc` の接続先とローカルは、
    並列の tool 呼び出しか、ログファイルを分けた裏の実行で流す
- 1 台が警告・失敗・タイムアウトになっても、ほかの台は止めずに最後まで待ち切る
- 各台の出力 (拾ったログ) と終了コードを持っておき、次の表に使う

### 3. 結果サマリ表を報告する

全台が終わったら、台ごとに `references/run-one.md` の「状態と備考を決める」で決めた 1 行を並べて報告する。

| マシン名 | OS | 状態 | 進めた commit | 備考・要手動対応 |
| --- | --- | --- | --- | --- |
| `<local>` | Windows / Linux / WSL / macOS | ✔ 成功 / ⚠ 警告あり / ✗ 失敗 / スキップ | repo ごとの commit 数・SHA 範囲 or 最新 | 要手動対応・警告の要約 |

- 同じ要手動対応 (gh のログイン切れなど) が複数の台に出たら、表の下にまとめて、台ごとに誰が何を打つかを並べる
- 拾ったログ (`local_log`) のパスは、失敗・警告の台だけ表の下に添える
