---
name: pjp-dotfiles-apply-all
description: >-
  /pjp-dotfiles-apply-all で呼ばれたとき、またはこの PC と hc でつながっている全マシンに
  dotfiles の最新化 (--self-update) と適用をまとめて並列実行したいときに使う。
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-apply-all

この PC (ローカル) と `hc machine ls` で `state == "connected"` の全マシンに対し、dotfiles の最新化 (`--self-update`) と適用を並列実行し、最後に結果サマリ表を報告する。

- 明示的に呼ばれたときは**事前確認なしで実行する**
- ハブの通常ルール（「ハブから dotfiles runner は打たない」）の例外として、この skill ではローカルの Windows runner を含め実行してよい

## 手順

### 1. 対象マシンの列挙と OS 判定

1. **ローカル PC の OS を判定する**:
   - Windows か、Linux / WSL / macOS かを判定する（シェル環境が bash なら `uname -s` で `Linux` / `Darwin` / `MINGW*`・`MSYS*`・`CYGWIN*` を確認、PowerShell なら `$IsWindows` や `$env:OS` を確認）
2. **`hc` 接続先を列挙する**:
   - `hc` が見つからない・実行できない場合は、接続先を「スキップ (`hc` 未導入)」として扱い、ローカル PC のみ実行する
   - `hc` が使える場合は `hc machine ls --json` を実行し、`machines` 配列を読む
   - `state == "connected"` のマシンを適用対象にする
   - `state != "connected"`（`disconnected`・`needs_login`・`unreachable` 等）のマシンは実行せず、状態名とともに「スキップ」として結果表に載せる
3. **`hc` 接続先の OS を判定する**（並列可）:
   - 各 `connected` マシンに `hc exec --on <machine> -- uname -s` を実行する
   - 終了コード 0 で `Linux` または `Darwin` が返れば Linux / WSL / macOS と判定する（`hc machine ls --json` の `target` に `wsl.exe` を含む場合や `/proc/version` に `microsoft` がある場合は表の OS 欄を `WSL` としてよい）。`MINGW*`・`MSYS*`・`CYGWIN*` が返れば Windows と判定する
   - `uname -s` が通らない場合は `hc exec --on <machine> -- pwsh -NoProfile -Command '$IsWindows'` を試し、`True` が返れば Windows と判定する
   - どちらも通らない場合は判定不能として結果表に記録し、そのマシンの適用はスキップする

### 2. 各マシンの適用コマンド

- **Windows (ローカル)**（`dotfiles --self-update apply` 本体。PowerShell profile 未読込でも動く形）:
  ```sh
  pwsh -NoProfile -Command '$p = Join-Path $HOME ghq\github.com\pollenjp\dotfiles\win\powershell\Invoke-DotfilesSelfUpdate.ps1; if (Test-Path -LiteralPath $p) { $env:NO_COLOR = 1; & $p apply; exit $LASTEXITCODE } else { Write-Output NO_DOTFILES_SETUP }'
  ```
- **Windows (`hc` 接続先)**:
  ```sh
  hc exec --on <machine> --timeout 600 --env NO_COLOR=1 -- pwsh -NoProfile -Command '$p = Join-Path $HOME ghq\github.com\pollenjp\dotfiles\win\powershell\Invoke-DotfilesSelfUpdate.ps1; if (Test-Path -LiteralPath $p) { & $p apply; exit $LASTEXITCODE } else { Write-Output NO_DOTFILES_SETUP }'
  ```
- **Linux / WSL / macOS (ローカル)**:
  ```sh
  if [ -x ~/dotfiles/setup ]; then NO_COLOR=1 ~/dotfiles/setup --self-update --update; else echo "NO_DOTFILES_SETUP"; fi
  ```
- **Linux / WSL / macOS (`hc` 接続先)**:
  ```sh
  hc exec --on <machine> --timeout 600 -- bash -lc 'if [ -x ~/dotfiles/setup ]; then NO_COLOR=1 ~/dotfiles/setup --self-update --update; else echo "NO_DOTFILES_SETUP"; fi'
  ```

注意:

- `hc exec` の既定タイムアウトは 60 秒のため、必ず `--timeout 600`（上限 10 分）を付ける。ローカル実行のシェル呼び出しも数分かかるため、タイムアウトを十分長く（600 秒目安）設定する
- Windows 向けコマンドは、呼び出し元のシェル（bash・Git Bash・PowerShell）で `$HOME` や `$LASTEXITCODE` が展開されると別 OS・別ユーザーのパスや誤った終了コードに化けるため、対象側の `pwsh` で評価される形（単引用符で囲み `Join-Path $HOME ...` を使う形）を保つ。`cmd.exe` から呼ぶ必要がある場合のみ、外側を `"` で囲み中の変数が展開されない形で渡す
- `NO_DOTFILES_SETUP` が出たマシンは dotfiles 未導入のため「スキップ」とする

### 3. 並列実行と完了待ち

- ローカル PC と `connected` な全マシンに対して適用コマンドを**並列**に起動し、全マシンの完了を待つ（並列ツール呼び出し、またはログファイルを分けてのバックグラウンド実行 + 完了待ち）
- 1 台が警告・失敗・タイムアウトになっても他のマシンは止めずに最後まで待ち切る
- 各マシンの出力と終了コードを保持し、次の結果集計に使う

### 4. 結果サマリ表の報告

全マシンの完了後、次の形式で結果サマリ表を報告する。

| マシン名 | OS | 状態 | 進めた commit | 備考・要手動対応 |
| --- | --- | --- | --- | --- |
| `<local>` | Windows / Linux / WSL / macOS | ✔ 成功 / ⚠ 警告あり / ✗ 失敗 / スキップ | repo ごとの commit 数・SHA 範囲 or 最新 | 要手動対応・警告の要約 |

状態の判定基準:

- **✔ 成功**: 終了コード 0 で、出力に警告やスキップがない
- **⚠ 警告あり**: 適用自体は完了したが警告・一部スキップがある（Windows で終了コード 1 かつ稼働中プロセスによる更新スキップや一部 clone の未更新警告のみ、Linux / WSL / macOS で終了コード 0 だが「警告のまとめ」が出た場合など）
- **✗ 失敗**: コマンド失敗・例外停止・runner 起動不可（Windows の終了コード 2 や手順失敗、Linux / WSL / macOS の終了コード非 0）・タイムアウト
- **スキップ**: `state != "connected"`、`hc` 未導入、`NO_DOTFILES_SETUP`

備考・要手動対応の欄には、出力に現れた次のような事項を漏れなく拾って記載する:

- `dotfiles.ps1` の更新に伴う PowerShell 再起動案内（「新しい PowerShell を開く」）
- 稼働中プロセス（`claude`・`agy`・`codex`・`herdr-app`・`ntn` 等）による更新スキップと再起動後の再適用案内
- 未 commit 変更・detached HEAD・fast-forward 不可・fetch 失敗による clone 更新スキップ
- UAC（管理者昇格）や設定ファイルの衝突など手動対応が必要な手順
- タイムアウトしたマシンへの手動実行案内
