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
| `introduced_in` | 任意 | string | 導入された SemVer (`MAJOR.MINOR.PATCH`、`v` 接頭辞なし)。機能 PR 作成時に任意で指定でき、未設定でも git 履歴と `CHANGELOG.md` 参照で完結する（版上げ PR で補完しない） |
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

## 版番号の基準・版を切る手順・`CHANGELOG.md` との連動

このリポジトリは [Semantic Versioning 2.0.0](https://semver.org/) に従って版番号 (`VERSION` と `nix/lib/version.nix`) を管理する。運用ガイドをここへ集約し、`CHANGELOG.md` の冒頭は簡潔なリンクのみに留めることで、今後の運用ガイド改訂 PR で `CHANGELOG.md` に差分が出ないようにする。

### 版番号の基準

- **MAJOR** (`X.0.0`): 旧互換エイリアス・旧状態ファイルフォールバックの撤去、ホスト定義スキーマの破壊的変更など、後方互換性のない変更
- **MINOR** (`x.Y.0`): 後方互換性を保った新機能・新しい道具やエージェント・新しい設定キー・配布バイナリの追加
- **PATCH** (`x.y.Z`): バグ修正・ドキュメント更新・CI 改善・依存パッケージ更新

### 版を切る時機と手順

- **機能・修正 PR**: 原則 `CHANGELOG.md` を書き換えない（並行して開いている PR どうしが `## Unreleased` で競合するため）。反映の要る変更なら、その PR の本文に「反映のときにすること」（利用者が打つコマンド・手で直すもの）を書いておく。通常 apply 以外の追加作業・手動 migration 手順が要る場合は、`migrations/<YYYYMMDD>-<slug>.md` を 1 件 1 ファイルで追加する（`introduced_in` は任意であり未設定でよい）。
- **版を切る時機**: 利用者の手元で反映（Linux・WSL・macOS の `~/dotfiles/setup --self-update --update`・Windows の `dotfiles --self-update apply`）が要る変更（新機能・修正）が `main` に入ったら、その日のうちか作業の区切りで版を切る。反映の要らない変更（文書・CI など）だけなら、次の版まで待ってかまわない。
- **版上げ PR（3 ファイル厳守）**: 変更対象は `.pjp/mq.toml` の `bump_pr_patterns` と一致する **`VERSION`・`nix/lib/version.nix`・`CHANGELOG.md` の 3 ファイルのみ**とし、**`migrations/*.md` は触らない**（版上げ PR が `migrations/*.md` を触ると `pjp mq` の自動 release が `bump_pr_patterns` 外エラーで止まるため。`introduced_in` が未設定でも `release-notes.sh` と `tools/dotfiles-migrations` は git 履歴と `CHANGELOG.md` 参照で完結する）。
  - 前の版のタグより後に merge した PR（`git log --first-parent v<前の版>..origin/main` の PR と本文）と、前タグ以降に追加された `migrations/*.md` を全部読み、`CHANGELOG.md` 冒頭の空の `## Unreleased` のすぐ下に `## <版> — <YYYY-MM-DD>` の節を足す。
  - `**反映のときにすること**`（追加された `migrations/` の ID や `migrations/<id>.md` への参照を含む）と `**変わったこと**` を PR をまたいで 1 つにまとめて書く（反映の順や重なる手順は 1 つにする）。`## Unreleased` に残っている項があれば、この節へ移す。
- **merge の直列化と Release 作成**: 版上げの PR が開いている間は、ほかの PR を merge しない（`CHANGELOG.md` と版の作り直しになるため）。複数の会話から merge・release を頼むときは、`pjp mq` が順番に進める（`nix/README.md` の「PR の merge と release を 1 本ずつ進める (pjp mq)」）。merge の後に merge commit へタグ `v<版>` を付けて push すると、`.github/workflows/release.yml` が公式 Release を作る。
- **自動検証**: `.github/scripts/release-notes.sh` と `tools/dotfiles-migrations lint` が構文と `CHANGELOG.md` 参照漏れを検証する。

## 既存の実行時検知型手順 (`local-flake-migrate.md`) との棲み分け

- `migrations/*.md`: **バージョン / commit 差分駆動**。特定の変更を跨いでアップグレードしたマシンに対して 1 回だけ実行・案内し、`applied.json` の `applied_migrations` で ID 単位に完了管理する。
- `nix/files/claude/skills/pjp-dotfiles-apply-all/references/local-flake-migrate.md`: **実行時状態検知駆動**。`~/dotfiles/flake.nix` の雛形版ヘッダを `setup.sh` が毎回検査して通知するため、バージョン差分ではなくホストの現在状態で発動する。両者は役割が異なるため二重登録しない。

## 検証コマンド

```sh
go -C tools/dotfiles-migrations tool dotfiles-migrations lint
```
