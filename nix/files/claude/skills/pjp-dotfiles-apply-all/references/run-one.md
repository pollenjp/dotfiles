# 1 台ぶんの手順 (OS の判定・最新化・適用・待つ・ログを拾う・状態と備考を決める)

1 台 (この PC (`local`) か、`hc machine ls` の machine 1 つ) に dotfiles の最新化・migration 確認 (`references/migrations.md`)・適用を流し、
結果の表の 1 行 (列は「マシン名」「OS」「状態」「進めた commit」「migration」「備考・要手動対応」の 6 つ) を作る。失敗・警告の台だけ、
拾ったログ (`local_log`) のパスを表の下に添える。`/pjp-dotfiles-apply-all` (台ごとに並列に回す) と `/pjp-dotfiles-apply-single` が、
この手順に従う。

- どちらもユーザーが打ったときだけ動くので、事前に確認せずに開始する（ただし `confirm` の migration は実行前に確認する）
- ハブの通常のルール (「ハブから dotfiles runner は打たない」) の例外として、ローカルの Windows の runner も打ってよい
- 線が切れた・script を使えない・タイムアウトした台のログを後で拾うときは、隣の `run-one-trouble.md` を読む

## 1. OS を判定する

- **ローカル**: bash なら `uname -s` (`Linux`・`Darwin`・`MINGW*`・`MSYS*`・`CYGWIN*`)、PowerShell なら `$IsWindows`・`$env:OS` で見る
- **hc の接続先**: `hc exec --on <machine> -- uname -s` を打つ
  - `Linux`・`Darwin` なら Linux / WSL / macOS (`hc machine ls --json` の `target` に `wsl.exe` を含む・`/proc/version` に `microsoft` が
    あるなら、表の OS 欄を `WSL` にしてよい)。`MINGW*`・`MSYS*`・`CYGWIN*` なら Windows
  - 通らなければ `hc exec --on <machine> -- pwsh -NoProfile -Command '$IsWindows'` を試し、`True` なら Windows
  - どちらも通らなければ、その台には流さない (状態は「スキップ」、備考に判定不能)

## 2. 最新化のみ流す (Stage 1)

pull 前の `~/.local/state/dotfiles/applied.json`・`VERSION`・`HEAD` を読んだあと、clone 更新のみを実行する (`references/migrations.md`)。

### Windows (ローカル / hc の接続先)

`Invoke-DotfilesSelfUpdate.ps1` を**引数なし**で呼ぶ (clone 更新のみで終了):

```sh
# ローカル
pwsh -NoProfile -Command '$p = Join-Path $HOME ghq\github.com\pollenjp\dotfiles\win\powershell\Invoke-DotfilesSelfUpdate.ps1; if (Test-Path -LiteralPath $p) { $env:NO_COLOR = 1; & $p; exit $LASTEXITCODE } else { Write-Output NO_DOTFILES_SETUP }'

# hc の接続先
hc exec --on <machine> --timeout 180 --env NO_COLOR=1 -- pwsh -NoProfile -Command '$p = Join-Path $HOME ghq\github.com\pollenjp\dotfiles\win\powershell\Invoke-DotfilesSelfUpdate.ps1; if (Test-Path -LiteralPath $p) { & $p; exit $LASTEXITCODE } else { Write-Output NO_DOTFILES_SETUP }'
```

### Linux / WSL / macOS (ローカル / hc の接続先)

```sh
# ローカル
if [ -x ~/dotfiles/setup ]; then NO_COLOR=1 ~/dotfiles/setup --self-update-only; else echo "NO_DOTFILES_SETUP"; fi

# hc の接続先
hc exec --on <machine> --timeout 180 -- bash -lc 'if [ -x ~/dotfiles/setup ]; then NO_COLOR=1 ~/dotfiles/setup --self-update-only; else echo "NO_DOTFILES_SETUP"; fi'
```

- 古い `setup.sh` で `--self-update-only` が知らないオプションエラーになった台は、Stage 3 を `--no-self-update` なし (`--self-update --update`) で流す

## 3. 通常 apply を流す (Stage 3)

Stage 1 の最新化と Stage 2 の `pre-apply` migration が済み、`blocking: true` の未適用項目が無い台に対して流す。

### Windows (ローカル)

`Invoke-DotfilesRunner.ps1` で `apply` を直接呼ぶ (Stage 1 で最新化済みのため再 fetch しない。完走時に `%USERPROFILE%\.local\state\dotfiles\applied.json` が自動更新される):

```sh
pwsh -NoProfile -Command '$c = Join-Path $HOME ghq\github.com\pollenjp\dotfiles; $l = Join-Path $c win\powershell\Invoke-DotfilesRunner.ps1; if (Test-Path -LiteralPath $l) { $env:NO_COLOR = 1; & $l $c apply; exit $LASTEXITCODE } else { Write-Output NO_DOTFILES_SETUP }'
```

### Windows (hc の接続先)

```sh
hc exec --on <machine> --timeout 600 --env NO_COLOR=1 -- pwsh -NoProfile -Command '$c = Join-Path $HOME ghq\github.com\pollenjp\dotfiles; $l = Join-Path $c win\powershell\Invoke-DotfilesRunner.ps1; if (Test-Path -LiteralPath $l) { & $l $c apply; exit $LASTEXITCODE } else { Write-Output NO_DOTFILES_SETUP }'
```

出力が無く `lost the line to <machine> during the call` などが返ったら、向こうでは runner が動き続けているかもしれない。**すぐ流し直さず**、
`run-one-trouble.md` の「Windows の接続先で線が切れたとき」のとおり、終わるのを待ってから 1 回だけ流し直す。

### Linux / WSL / macOS (ローカル)

回線をまたがないので、そのまま流す (数分かかるので、tool の timeout は 600 秒ほどにする。完走時に `~/.local/state/dotfiles/applied.json` が自動更新される):

```sh
if [ -x ~/dotfiles/setup ]; then NO_COLOR=1 ~/dotfiles/setup --update; else echo "NO_DOTFILES_SETUP"; fi
```

### Linux / WSL / macOS (hc の接続先): 回線から切り離して流す

`hc exec` 1 本で setup の終わりまで待たない (線が切れると出力を全部失い、setup が向こうで動き続けていても結果が分からなくなる。
`--timeout` の上限の 600 秒より長くかかることもある)。向こうで切り離して起こし、終わるのを見に行き、ログを拾う script を、**裏で**
(Bash tool の `run_in_background`) 流す (全体で 30 分まで待つ。複数の台は並べて起こす):

```sh
bash "@SKILL_DIR@/scripts/detached-apply.sh" <machine> --no-self-update --out <scratchpad>/dotfiles-apply
```

- Stage 1 で `--self-update-only` が使えなかった古い clone の台だけ、`--no-self-update` を外して流す
- 線が切れても script が待ち直す。向こうで setup がもう動いていれば二重に起こさない (前に切り離して起こしたものなら、それを待って結果を拾う。
  手で打ったものなら、終わるのを待ってから起こす)
- 標準エラーに `needs_login` と出たら、人が手元の端末で `hc machine login <machine>` を打つ要がある (ユーザーに伝える)
- 起こし方・向こうのログの置き場所・待つ長さを変える環境変数は、`@SKILL_DIR@/scripts/` の 2 つの script の頭のコメントにある

<!-- dotfiles-ref.LINT.IfChange(apply-output) -->
最後に標準出力へ出す行 (途中の様子は標準エラー):

| 行 | 値 |
| --- | --- |
| `result:` | `rc` (終わった)・`timeout` (上限を超えた)・`gone` (終了コードを書かずに消えた。向こうの再起動などで殺された)・`skip` (`~/dotfiles/setup` が無い) |
| `rc:` | setup の終了コード (`result: rc` のとき) |
| `started:` | `<時刻> <起こし方>` (`systemd-run`・`setsid`・`nohup`・`adopted`) |
| `remote_log:` | 向こうのログのパス |
| `local_log:` | 拾ったログのパス。状態と備考は、このファイルを読んで決める |
| `lost_line:` | `hc exec` が返らなかった回数 |

終了コードは `result: rc`・`skip` で 0、`timeout` で 3、`gone` で 4。
<!-- dotfiles-ref.LINT.ThenChange(nix/files/claude/skills/pjp-dotfiles-apply-all/scripts/detached-apply.sh:apply-output) -->

## 4. 状態と備考を決める

出力 (ローカルと Windows はコマンドの出力、hc の接続先の Linux / WSL / macOS は `local_log` のファイル) と終了コードで決める。

### 状態

- **✔ 成功**: 終了コード 0 で、出力に警告もスキップも無い
- **⚠ 警告あり**: 適用は済んだが、警告・一部のスキップがある (Windows の終了コード 1 で、稼働中のプロセスによる更新のスキップや一部の
  clone の未更新の警告だけ・Linux / WSL / macOS の終了コード 0 で「警告のまとめ」が出た、など)
- **✗ 失敗**: コマンドの失敗・例外での停止・runner を起こせない (Windows の終了コード 2 や手順の失敗、Linux / WSL / macOS の 0 でない
  終了コード)・`result: timeout` (備考に「タイムアウト (向こうで動いているかもしれない)」と `remote_log` のパス)・`result: gone` (備考に
  「向こうで終了コードを書かずに止まった」と `remote_log` のパス)
- **スキップ**: `state` が `connected` でない・`hc` が無い・`NO_DOTFILES_SETUP` (`result: skip`)・OS を判定できない・`blocking: true` の未適用 `pre-apply` migration があるため停止

### 進めた commit

Stage 1 の `--self-update` 出力から、repo (clone) ごとに進めた commit の数と SHA の範囲を拾う。進めていなければ「最新」。

### migration

Stage 2・Stage 4 の結果を要約する (`auto 1 件適用`・`confirm 1 件適用`・`manual 1 件案内`・`blocking 停止`・`なし` 等)。

### 備考・要手動対応

出力に出た次のことを漏れなく拾い、どのマシンで誰が何を打つかまで書く。

- `dotfiles.ps1` の更新に伴う PowerShell の再起動の案内 (「新しい PowerShell を開く」)
- 稼働中のプロセス (`claude`・`agy`・`codex`・`herdr-app`・`ntn` など) による更新のスキップと、再起動の後の再適用の案内
- clone の更新のスキップ (未 commit の変更・detached HEAD・fast-forward できない・upstream が無い)
- `!! 取得 (fetch) に失敗しました`: clone のパスと、続く行の案内。gh のログインが切れている (`HTTP 401`・`gh の資格情報では取れず` が
  出る・そのマシンの `gh auth status` が 401) なら、そのマシンで人が `gh auth refresh -h github.com` を打つよう案内する (hc の接続先なら
  `hc run --on <machine>` の端末か SSH で。ブラウザでの認可が要るので、エージェントは代わりに打たない)
- `<…>/flake.nix は前の雛形から作られています`・`ローカル flake が dotfiles-private の nix/ を読んでいません`: そのマシンで、隣の
  `local-flake-migrate.md` の手順を流すよう案内する。適用の流れの中では移さない (書き換える前に確認の要る手順なので、表に載せて止める)
- `手順 5: ~/.config/mise/config.toml の [tools] に、setup が書かない名前が残っている` と、次の行の名前: そのマシンで手で消すよう
  案内する (残っていると、Nix 側にもある道具で mise の shim が先に使われる)
- `plugin を入れられませんでした: <plugin>@<marketplace>`: 続く行の案内 (`claude plugin marketplace update <marketplace>` の後に
  `~/dotfiles/setup --steps bootstrap-claude-plugins`)
- `Claude Code を再起動すると有効になります`: そのマシンで動いている Claude Code を起こし直すと、新しい plugin・skill・設定が効く
- UAC (管理者への昇格) や設定ファイルの衝突など、手で対応する要がある手順
- タイムアウトした台: 向こうのログのパス (`remote_log`) と、拾い方 (`run-one-trouble.md` の「手で起こす・見る・拾う」の `status` と `log` の
  コマンド)
- `lost_line` が 1 以上: 「線が N 回切れた (待ち直してログを拾った)」。`started` が `adopted`: 「前に起こした setup (<時刻>) の結果」
