# migrations/

dotfiles のアップグレード時に追加作業・手動対応が要る変更を、1 件 1 ファイルの Markdown (`<YYYYMMDD>-<slug>.md`) で記録する正本ディレクトリ。

`/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single` の実行時に、各マシンの適用済み状態 (`~/.local/state/dotfiles/applied.json`) とリポジトリの差分を `tools/dotfiles-migrations` が照合し、未適用の migration をフェーズ順・自律度別に処理する。

## ファイル命名規則

- パス: `migrations/<YYYYMMDD>-<slug>.md`
  - `<YYYYMMDD>`: 実在する暦日 8 桁（例: `20261226`）
  - `<slug>`: ASCII 小文字英数字とハイフン (`^[a-z0-9]+(-[a-z0-9]+)*$`)。先頭末尾ハイフン・連続ハイフン不可
- `migrations/README.md` 以外のファイルやサブディレクトリは置かない（`tools/dotfiles-migrations lint` が拒否する）
- 過去の版向けの遡及ファイルは作らない。新規 PR から必要な変更のみ追加する

## YAML frontmatter スキーマ

先頭に `---` で囲んだ YAML frontmatter を置き、続けて Markdown 本文を書く。未定義キー・重複キー・空本文は `lint` が拒否する。

<!-- dotfiles-ref.LINT.IfChange(migration-frontmatter) -->
| フィールド | 必須 | 型 | 説明・制約 |
| --- | --- | --- | --- |
| `id` | 必須 | string | ファイル名 stem (`<YYYYMMDD>-<slug>`) と完全一致。リポジトリ全体で重複不可 |
| `title` | 必須 | string | 1 行の要約（改行不可・非空） |
| `os` | 必須 | string[] | 対象 OS。`linux`・`wsl`・`macos`・`windows` から 1 つ以上（重複不可） |
| `phase` | 必須 | string | 実行タイミング: `pre-apply`（通常 apply の前）または `post-apply`（通常 apply の後） |
| `mode` | 必須 | string | エージェントの自律度: `auto` / `confirm` / `manual` |
| `blocking` | 任意 | bool | 既定 `false`。`phase: pre-apply` かつ `mode: manual` で通常 apply 自体を止めるべき時のみ `true` を許可 |
| `introduced_in` | 任意 | string | 導入された SemVer (`MAJOR.MINOR.PATCH`、`v` 接頭辞なし)。未設定のまま未リリース `main` で動作し、版上げ PR で補完できる |
| `condition` | 任意 | string | 対象ホストの条件説明または判定コマンド（1 行）。条件を満たさないホストでは `skipped` として記録する |
<!-- dotfiles-ref.LINT.ThenChange(tools/dotfiles-migrations/internal/migrations/schema.go:migration-frontmatter) -->

### 記述例

```markdown
---
id: 20261226-example-hub-reinit
title: ハブ設定の雛形を更新するため pjp hub init を再実行する
os: [linux, wsl, macos]
phase: post-apply
mode: auto
condition: "~/h/.git が存在するハブホストのみ"
---

## 対象条件

`~/h` にハブが存在するホスト。

## 手順

```sh
pjp hub init
```

## 確認方法

終了コード 0 で完了し、最新の hook 登録が反映されていること。
```

## `mode` の判断基準（自律度の境界）

| `mode` | 対象となる操作 | エージェントの振る舞い |
| --- | --- | --- |
| `auto` | 安全な冪等コマンド（再生成・再登録・キャッシュ掃除など、既存ユーザー設定を破壊せず何度実行しても安全なコマンド） | 対象条件を満たせば事前確認なしで自動実行し、`applied.json` に `applied`（対象外なら `skipped`）を記録する |
| `confirm` | 既存設定ファイルの書き換え・不要ファイルや設定キーの削除・プロセス再起動を伴う更新など、差分確認や巻き戻し判断が要る操作 | 実行前に差分・対象ホスト・コマンドをまとめて提示し、ユーザー承認後に実行する |
| `manual` | GUI / UI 操作・ブラウザでの OAuth 認可・OS 再起動・UAC 操作・組織管理設定など、人手が必須の操作 | エージェントは実行せず、結果報告の一覧へまとめて案内し `manual-notified` を記録する |

## `phase` と `blocking` の使い分け

- `pre-apply`: 通常 apply (`~/dotfiles/setup --update` / `dotfiles apply`) の前に済ませる必要がある手順（例: 稼働中アプリを止めないと apply が進めない、旧設定の事前退避が要る）。
  - `mode: manual` かつ通常 apply をそのまま流すと破損・失敗するケースだけ `blocking: true` を付ける。`blocking: true` の未適用項目がある場合、そのホストの通常 apply は停止する。
- `post-apply`: 通常 apply 完了後に新しいバイナリ・設定を使って行う手順（例: 新しい `pjp` バイナリでの `pjp hub init` 再実行、新 hook の信頼し直し案内）。

## `CHANGELOG.md` との連動

- **機能・修正 PR**: 引き続き `CHANGELOG.md` は編集しない。アップグレード時の追加・手動対応が要る場合は `migrations/<YYYYMMDD>-<slug>.md` を追加し、PR 本文の「反映のときにすること」にも要点を書く。
- **版上げ PR**: 前タグ以降に追加された `migrations/*.md` を確認し、`CHANGELOG.md` の新バージョン節にある `**反映のときにすること**` へ要点を転記し、各 migration の ID（または `migrations/<id>.md`）を参照する。必要に応じて `introduced_in` にその版番号を補完する。
- `.github/scripts/release-notes.sh` と `tools/dotfiles-migrations lint` が構文と `CHANGELOG.md` 参照漏れを検証する。

## 既存の実行時検知型手順 (`local-flake-migrate.md`) との棲み分け

- `migrations/*.md`: **バージョン / commit 差分駆動**。特定の変更を跨いでアップグレードしたマシンに対して 1 回だけ実行・案内し、`applied.json` の `applied_migrations` で ID 単位に完了管理する。
- `nix/files/claude/skills/pjp-dotfiles-apply-all/references/local-flake-migrate.md`: **実行時状態検知駆動**。`~/dotfiles/flake.nix` の雛形版ヘッダを `setup.sh` が毎回検査して通知するため、バージョン差分ではなくホストの現在状態で発動する。両者は役割が異なるため二重登録しない。

## 検証コマンド

```sh
go -C tools/dotfiles-migrations tool dotfiles-migrations lint
```
