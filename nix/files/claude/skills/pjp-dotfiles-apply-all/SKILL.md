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

この PC (ローカル) と `hc machine ls` で `state == "connected"` の全マシンに、dotfiles の最新化 (`--self-update`) と適用を並列に流し、
最後に結果の表を報告する。

<!-- @agent: agy -->
- ユーザーが `/pjp-dotfiles-apply-all` と名指ししたときだけ動く (agy には自分では呼ばない設定が無いので、自分の判断では使わない)
<!-- @end -->
- 呼ばれたら**事前確認なしで実行する** (打ったことが実行の指示)
- ハブの通常ルール（「ハブから dotfiles runner は打たない」）の例外として、ローカルの Windows runner も実行してよい
- 1 台だけに流すのは `/pjp-dotfiles-apply-single <machine>` (これも明示呼び出し専用。自分からは呼ばず、ユーザーに打ってもらう)

| 読むとき | ファイル |
| --- | --- |
| 台ごとに流す (OS の判定・適用・待つ・状態と備考を決める)。いつも | `references/run-one.md` |
| 線が切れた・script を使えない・タイムアウトした台のログを後で拾う | `references/run-one-trouble.md` |
| 適用の後に、ローカル flake (`~/dotfiles/flake.nix`) が古い雛形のままだと分かった (setup が「前の雛形から作られています」と出す・switch が「option が無い」で落ちる) | `references/local-flake-migrate.md` (setup の知らせもこのパスを指す) |

## 手順

### 1. 対象を並べる

- `hc machine ls --json` の `machines` を読む。対象は、ローカル PC と `state == "connected"` のマシン
- `connected` でないマシン（`disconnected`・`needs_login`・`unreachable` 等）は流さず、状態名とともに「スキップ」として結果表に載せる
- `hc` が見つからない・実行できない場合は、接続先を「スキップ (`hc` 未導入)」として扱い、ローカル PC だけに流す

### 2. 台ごとに `references/run-one.md` を並列に回す

- OS の判定は並列の tool 呼び出しで一度に打つ。Linux / WSL / macOS の接続先は `detached-apply.sh` を台ごとに裏で起こし、Windows の
  接続先とローカルは、並列の tool 呼び出しか、ログファイルを分けた裏の実行で流す
- 1 台が警告・失敗・タイムアウトになっても、ほかの台は止めずに最後まで待ち切る

### 3. 結果サマリ表を報告する

全台が終わったら、台ごとに `references/run-one.md` の「状態と備考を決める」で決めた 1 行を並べる。

| マシン名 | OS | 状態 | 進めた commit | 備考・要手動対応 |
| --- | --- | --- | --- | --- |
| `<local>` | Windows / Linux / WSL / macOS | ✔ 成功 / ⚠ 警告あり / ✗ 失敗 / スキップ | repo ごとの commit 数・SHA 範囲 or 最新 | 要手動対応・警告の要約 |

- 同じ要手動対応 (gh のログイン切れなど) が複数の台に出たら、表の下にまとめて、台ごとに誰が何を打つかを並べる
- 失敗・警告の台の、拾ったログ (`local_log`) のパスを表の下に添える
