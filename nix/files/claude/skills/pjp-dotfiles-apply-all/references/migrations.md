# アップグレード時の migration と CHANGELOG 差分対応 (4 段階フロー)

`/pjp-dotfiles-apply-all` と `/pjp-dotfiles-apply-single` で、各マシンの適用済み状態 (`~/.local/state/dotfiles/applied.json`) と
`migrations/<YYYYMMDD>-<slug>.md`・`CHANGELOG.md` の差分を照合しながら、安全に適用と migration を行う手順。

## 全体フロー (4 段階)

1. **最新化と差分抽出（並列）**: OS 判定・pull 前状態読取 → `--self-update` のみ実行 → `dotfiles-migrations plan` で未適用 migration と `CHANGELOG.md` 要点を抽出
2. **`pre-apply` migration**: `auto` 自動実行、`confirm` まとめて確認、`manual` は案内へ積む（`blocking: true` のみ通常 apply 停止）
3. **通常 apply（並列）**: `blocking: true` で止まっていない全台へ通常 apply を流す（完走時に `applied.json` の `version`・`commit` が自動更新される）
4. **`post-apply` migration と報告**: `auto` 自動実行、`confirm` まとめて確認、実施結果を各台の `applied.json` へ記録し、サマリ表・`manual` 一覧・`CHANGELOG.md` 要点を報告

既存の実行時状態検知型手順 (`local-flake-migrate.md`) は `setup.sh` の出力から別途拾うため、この手順とは独立して従来どおり案内する。

---

## Stage 1: 最新化と差分抽出（並列）

### 1-1. pull 前の状態を読む

各台で OS を判定 (`run-one.md` の「1. OS を判定する」) すると同時に、pull 前の以下を並列に読む。

- 適用済み状態ファイル: `~/.local/state/dotfiles/applied.json`（Windows は `%USERPROFILE%\.local\state\dotfiles\applied.json`）。無ければ空扱い
- pull 前 `VERSION` と `HEAD` SHA:
  - Linux / WSL / macOS: `cat <clone>/VERSION` と `git -C <clone> rev-parse HEAD`（`<clone>` は `~/dotfiles/setup` の実体先、または `$(ghq root)/github.com/pollenjp/dotfiles`）
  - Windows: `$HOME\ghq\github.com\pollenjp\dotfiles\VERSION` と `git -C "$HOME\ghq\github.com\pollenjp\dotfiles" rev-parse HEAD`

### 1-2. `--self-update` のみ並列実行する

- **Linux / WSL / macOS**: `NO_COLOR=1 ~/dotfiles/setup --self-update-only`（hc 接続先は `hc exec --on <machine> --timeout 180` で流す）。
  古い `setup.sh` が `--self-update-only` を知らない場合は、その台のみ Stage 3 の既定 (`--self-update --update`) へフォールバックし、pull 後に差分を確認する
- **Windows**: `Invoke-DotfilesSelfUpdate.ps1` を**引数なし**で流す（clone 更新のみで終了する。`run-one.md` の「2. 最新化のみ流す (Stage 1)」）

### 1-3. `dotfiles-migrations plan` で差分を抽出する

最新化後のオーケストレータ手元の `<dotfiles>` に対して、対象台ごとに `plan` を流す（リモート台の `applied.json` は標準入力 `--state -` で渡すため、ターゲット台に `go` は不要）:

```sh
go -C <dotfiles>/tools/dotfiles-migrations tool dotfiles-migrations plan \
  --repo <dotfiles> \
  --os <linux|wsl|macos|windows> \
  --state - \
  --before-version <pull前のVERSION> \
  --before-commit <pull前のHEAD> \
  --format json < <その台のapplied.json>
```

- `applied.json` が未作成の台は空の入力（または存在しないパス）を渡す。`--before-commit` / `--before-version` があれば初回ベースライン保護 (`baseline: "before"`) で新規追加分のみ対象になる
- 既に手動 pull 済み等で `applied.json` も `before-commit` も不明な場合は `baseline: "unknown"` となり、安全側として `auto` も実効 `effective_mode: "confirm"` へ格上げされる
- **オーケストレータに `go` が無い場合のフォールバック**: `<dotfiles>/migrations/*.md` の frontmatter と `CHANGELOG.md` の `**反映のときにすること**` を直接読み、対象 OS・`applied.json` 未記載・`git -C <dotfiles> log <before-commit>..HEAD --diff-filter=A -- migrations/` で手動照合する（基準不明時は `auto` も `confirm` 扱い）

---

## Stage 2: `pre-apply` migration

`plan` の `pre_apply` を `id` 順に処理する。

| `effective_mode` | 振る舞い |
| --- | --- |
| `auto` | `condition` を満たすか確かめ、満たせば事前確認なしで実行して `applied`（対象外なら `skipped`）を控える |
| `confirm` | 複数台分を 1 回にまとめ、対象マシン・ID・変更差分・実行コマンドを提示してユーザー承認後に実行する（拒否時は `skipped`） |
| `manual` | 実行せず最終報告の `manual` 一覧へ積む。`blocking: true` の未適用項目がある台は **Stage 3 の通常 apply を止める** |

---

## Stage 3: 通常 apply（並列）

`blocking: true` で止まっていない全台へ通常 apply を並列に流す (`run-one.md` の「3. 通常 apply を流す (Stage 3)」)。

- Stage 1 で最新化を済ませた Linux / WSL / macOS は、ローカルなら `NO_COLOR=1 ~/dotfiles/setup --update`、hc 接続先なら `detached-apply.sh <machine> --no-self-update --out <scratchpad>/dotfiles-apply` を使う
- Stage 1 で最新化を済ませた Windows は `Invoke-DotfilesRunner.ps1 <clone> apply` を使う（再 fetch を防ぐ）
- 完走すると各台の `~/.local/state/dotfiles/applied.json` の `version`・`commit`・`updated_at` が自動で原子的更新される（既存 `applied_migrations` は保持）

---

## Stage 4: `post-apply` migration・記録・報告

### 4-1. `post-apply` を処理する

Stage 3 が完走した台（✔ 成功・⚠ 警告あり）に対して、`plan` の `post_apply` を Stage 2 と同じ基準（`auto` 自動実行 / `confirm` 複数台まとめて確認 / `manual` 案内一覧へ積む）で処理する。通常 apply が失敗した台では `post-apply` を走らせない。

### 4-2. 完了した migration ID を `applied.json` へ記録する

実施した（または対象外・案内済みの）ID を、オーケストレータ側で `dotfiles-migrations mark` を使って各台の最新 `applied.json` へマージして書き戻す:

```sh
# ローカル台
go -C <dotfiles>/tools/dotfiles-migrations tool dotfiles-migrations mark \
  --state ~/.local/state/dotfiles/applied.json \
  --id <id> --status <applied|skipped|manual-notified> [--note "<要約>"] --in-place

# リモート台 (最新の applied.json を取得 → mark で新 JSON を生成 → 一時ファイル経由で原子的書き戻し)
go -C <dotfiles>/tools/dotfiles-migrations tool dotfiles-migrations mark \
  --state - --id <id> --status <applied|skipped|manual-notified> [--note "<要約>"] \
  < <取得したapplied.json> > <scratchpad>/<machine>-applied.json
```

- リモート台へ書き戻すときは、必ず同一ディレクトリ内の一時ファイルへ書いてから `mv -f`（Windows PowerShell は `Move-Item -Force`）で原子的に置き換える

### 4-3. サマリ表と案内を報告する

`run-one.md` の表（6 列: マシン名・OS・状態・進めた commit・migration・備考・要手動対応）の下に、次をまとめて添える:

- 未実行の `manual` migration 一覧（対象マシン・ID・`blocking` の有無・手順要点）
- 今回の版差分で該当した `CHANGELOG.md`「反映のときにすること」の要点
- 複数台に共通する要手動対応と、失敗・警告台の `local_log` パス
