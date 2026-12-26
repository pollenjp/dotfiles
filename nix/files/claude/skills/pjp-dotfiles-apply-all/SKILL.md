---
name: pjp-dotfiles-apply-all
description: >-
  この PC と hc でつながっている全マシンに、dotfiles の最新化・version 差分と migration 確認・適用を
  4 段階で並列実行する。全マシンに setup と Windows の runner を流す重い操作なので、ユーザーが名指ししたときだけ使う
disable-model-invocation: true
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-apply-all

この PC (ローカル) と `hc machine ls` で `state == "connected"` の全マシンに、dotfiles の最新化 (`--self-update`)・未適用 migration と
`CHANGELOG.md` 差分の確認・適用を 4 段階で並列に流し、最後に結果の表と要手動対応を報告する。

- ユーザーが名指ししたとき (`/pjp-dotfiles-apply-all`。Codex は `$pjp-dotfiles-apply-all`) だけ動く。自分の判断では使わない
- 呼ばれたら**事前確認なしで開始する** (打ったことが実行の指示。ただし `confirm` の migration は実行前に差分・コマンドを確認する)
- ハブの通常ルール（「ハブから dotfiles runner は打たない」）の例外として、ローカルの Windows runner も実行してよい
- 1 台だけに流すのは `/pjp-dotfiles-apply-single <machine>` (これも明示呼び出し専用。自分からは呼ばず、ユーザーに打ってもらう)

| 読むとき | ファイル |
| --- | --- |
| 4 段階の migration フロー (`dotfiles-migrations plan` / `mark`・自律度境界・記録)。いつも | `references/migrations.md` |
| 台ごとの OS 判定・最新化・適用・待つ・状態と備考を決める。いつも | `references/run-one.md` |
| 線が切れた・script を使えない・タイムアウトした台のログを後で拾う | `references/run-one-trouble.md` |
| 適用の後に、ローカル flake (`~/dotfiles/flake.nix`) が古い雛形のままだと分かった (setup が「前の雛形から作られています」と出す・switch が「option が無い」で落ちる) | `references/local-flake-migrate.md` (setup の知らせもこのパスを指す) |

## 手順

### 1. 対象を並べる

- `hc machine ls --json` の `machines` を読む。対象は、ローカル PC と `state == "connected"` のマシン
- `connected` でないマシン（`disconnected`・`needs_login`・`unreachable` 等）は流さず、状態名とともに「スキップ」として結果表に載せる
- `hc` が見つからない・実行できない場合は、接続先を「スキップ (`hc` 未導入)」として扱い、ローカル PC だけに流す

### 2. 4 段階フローで並列に回す (`references/migrations.md`・`references/run-one.md`)

1. **最新化と差分抽出（並列）**: 全台の OS 判定・pull 前 `applied.json` / `VERSION` / `HEAD` 読取 → `--self-update` のみ並列実行 → `dotfiles-migrations plan` で未適用 migration と `CHANGELOG.md`「反映のときにすること」を抽出
2. **`pre-apply` migration**: `auto` は条件確認のうえ自動実行、`confirm` は複数台分をまとめて確認してから実行、`manual` は案内へ積む（`blocking: true` の台のみ Stage 3 を停止）
3. **通常 apply（並列）**: `blocking: true` で止まっていない全台へ適用を並列に流す（Linux / WSL / macOS 接続先は `detached-apply.sh --no-self-update` を裏で起こし、完走時に各台の `applied.json` が自動更新される）。1 台が警告・失敗・タイムアウトになっても、ほかの台は止めずに最後まで待ち切る
4. **`post-apply` migration と記録**: 完走した台に `post-apply`（`auto` / `confirm` / `manual`）を処理し、完了 ID を各台の `applied.json` へ `dotfiles-migrations mark` で書き戻す

### 3. 結果サマリ表を報告する

全台が終わったら、台ごとに `references/run-one.md` の「4. 状態と備考を決める」で決めた 1 行を並べる。

| マシン名 | OS | 状態 | 進めた commit | migration | 備考・要手動対応 |
| --- | --- | --- | --- | --- | --- |
| `<local>` | Windows / Linux / WSL / macOS | ✔ 成功 / ⚠ 警告あり / ✗ 失敗 / スキップ | repo ごとの commit 数・SHA 範囲 or 最新 | 実施件数・要確認・manual or なし | 要手動対応・警告の要約 |

- 未実行の `manual` migration 一覧と、該当した `CHANGELOG.md`「反映のときにすること」の要点を表の下にまとめる
- 同じ要手動対応 (gh のログイン切れなど) が複数の台に出たら、表の下にまとめて、台ごとに誰が何を打つかを並べる
- 失敗・警告の台の、拾ったログ (`local_log`) のパスを表の下に添える
