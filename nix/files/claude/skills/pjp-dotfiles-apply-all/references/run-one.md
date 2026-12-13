# 1 台ぶんの手順 (OS の判定・適用・待つ・ログを拾う・状態と備考を決める)

1 台 (この PC (`local`) か、`hc machine ls` の machine 1 つ) に dotfiles の最新化と適用を流し、結果の表の 1 行
(マシン名・OS・状態・進めた commit・備考) を作る。pjp-dotfiles-apply-all は台ごとにこの手順を並列に回し、1 台だけに流す skill も
この手順に従う。

- skill (`/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single`。どちらもユーザーが打ったときだけ動く) から来たときは、事前に確認せずに流す
- ハブの通常のルール (「ハブから dotfiles runner は打たない」) の例外として、ローカルの Windows の runner も打ってよい

## 1. OS を判定する

- **ローカル**: shell が bash なら `uname -s` (`Linux`・`Darwin`・`MINGW*`・`MSYS*`・`CYGWIN*`)、PowerShell なら `$IsWindows`・`$env:OS` で見る
- **hc の接続先**: `hc exec --on <machine> -- uname -s` を打つ
  - 終了コード 0 で `Linux` か `Darwin` なら Linux / WSL / macOS (`hc machine ls --json` の `target` に `wsl.exe` を含む・
    `/proc/version` に `microsoft` があるなら、表の OS 欄を `WSL` にしてよい)。`MINGW*`・`MSYS*`・`CYGWIN*` なら Windows
  - `uname -s` が通らなければ `hc exec --on <machine> -- pwsh -NoProfile -Command '$IsWindows'` を試し、`True` なら Windows
  - どちらも通らなければ判定不能として表に載せ、その台には流さない (状態は「スキップ」、備考に判定不能)

## 2. 流す

### Windows (ローカル)

`dotfiles --self-update apply` の本体を、PowerShell の profile を読まずに動く形で打つ:

```sh
pwsh -NoProfile -Command '$p = Join-Path $HOME ghq\github.com\pollenjp\dotfiles\win\powershell\Invoke-DotfilesSelfUpdate.ps1; if (Test-Path -LiteralPath $p) { $env:NO_COLOR = 1; & $p apply; exit $LASTEXITCODE } else { Write-Output NO_DOTFILES_SETUP }'
```

### Windows (hc の接続先)

```sh
hc exec --on <machine> --timeout 600 --env NO_COLOR=1 -- pwsh -NoProfile -Command '$p = Join-Path $HOME ghq\github.com\pollenjp\dotfiles\win\powershell\Invoke-DotfilesSelfUpdate.ps1; if (Test-Path -LiteralPath $p) { & $p apply; exit $LASTEXITCODE } else { Write-Output NO_DOTFILES_SETUP }'
```

**線が切れたとき** (`{"error":{"kind":"unavailable","message":"lost the line to <machine> during the call"}}` などが返り、出力が無い):
向こうでは runner が動き続けているかもしれない。すぐ流し直さず、終わるのを待ってから 1 回だけ流し直す (apply は何度流しても
同じ所に落ち着く)。

1. `hc machine ls --json` で、その machine の `state` が `connected` に戻るのを 10 秒ほどごとに待つ
2. 向こうで runner (`dotfiles-win.exe`) と、それを起こす `Invoke-DotfilesSelfUpdate.ps1` の pwsh が動いていないかを 10 秒ほどごとに見る。
   `BUSY` の間は待ち、`IDLE` になったら上の適用のコマンドを打ち直す:

   ```sh
   hc exec --on <machine> -- pwsh -NoProfile -Command '$p = @(Get-Process dotfiles-win -ErrorAction SilentlyContinue) + @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq "pwsh.exe" -and $_.ProcessId -ne $PID -and $_.CommandLine -match "Invoke-DotfilesSelfUpdate" }); if ($p.Count) { "BUSY" } else { "IDLE" }'
   ```

3. 1 と 2 は合わせて 30 分ほどで打ち切り、状態を「✗ 失敗」、備考を「タイムアウト (線が切れた。向こうで動いているかもしれない)」にする。
   打ち直しの出力で状態と備考を決め、備考に「線が切れたので、終わるのを待って流し直した」と添える

### Linux / WSL / macOS (ローカル)

回線をまたがないので、そのまま流す (数分かかるので、tool の timeout は 600 秒ほどにする):

```sh
if [ -x ~/dotfiles/setup ]; then NO_COLOR=1 ~/dotfiles/setup --self-update --update; else echo "NO_DOTFILES_SETUP"; fi
```

### Linux / WSL / macOS (hc の接続先): 回線から切り離して流す

`hc exec` 1 本で setup の終わりまで待たない。線が切れると (下の「線が切れるわけ」)、`hc exec` は出力を全部失って返り、setup が
向こうで動き続けていても結果が分からなくなる。setup は向こうで回線から切り離して起こし、短い `hc exec` で終わるのを見に行き、
ログはファイルから拾う。これを 1 本でする script を、**裏で** (Bash tool の `run_in_background`) 流す (全体で 30 分まで待つので、
前で流すと tool の timeout 600 秒を超える。複数の台は並べて起こす):

```sh
bash "@SKILL_DIR@/scripts/detached-apply.sh" <machine> --out <scratchpad>/dotfiles-apply
```

script がすること:

- 向こうで `@SKILL_DIR@/scripts/target.sh` を `hc exec --on <machine> -i -- bash -l -s -- <コマンド>` の標準入力で流す
  (向こうに何も置かない)。setup は `~/dotfiles/setup --self-update --update` で、ログを `~/.cache/dotfiles-apply/<時刻>.log`、
  終了コードを `~/.cache/dotfiles-apply/<時刻>.rc` に書く (`<時刻>` は `YYYYMMDD-HHMMSS`。30 日より古いものは消す)
- 起こし方: linger があり (`loginctl show-user` の `Linger=yes`) `systemd-run --user` が通れば、user の manager の transient unit
  `dotfiles-apply-<時刻>` (`--collect`)。linger が無い (最後のログインが閉じると user の manager ごと止まる)・systemd の無い所は
  `setsid nohup`。`setsid` も無い macOS は、job control を入れた `nohup`
- **二重に起こさない**: 起こす前に、向こうで setup (シェルが `…/dotfiles/setup` か `…/nix/scripts/setup.sh` を流している process) と
  `home-manager switch` が動いていないかを argv で見る
  - 前に切り離して起こした setup (終了コードの無いログがあり、それを書く process が生きている) なら、新しく起こさずにそれを待ち、
    そのログを拾う (`started: <時刻> adopted`)。同じ `--self-update --update` なので、終わりを待てば流したのと同じになる
  - ほかの setup (手で打ったもの・前の `hc exec` で直に流して線が切れたもの) なら、終わるのを待ってから起こす
- **待ち方**: 10 秒ごとに短い `hc exec` (`--timeout 60`) で `.rc` を見に行く。返らない (lost the line など。手で読むには
  hc の出力の `{"error":…}`) ときは、`hc machine ls --json` の `state` が `connected` に戻るのを待って見直す (state を読むのは jq、
  無ければ pwsh。どちらも無ければ 10 秒待って見直す)。`needs_login` なら、人が手元の端末で `hc machine login <machine>` を
  打つ要がある、と標準エラーに 1 回出す。全体の上限は 30 分 (`DOTFILES_APPLY_LIMIT` 秒)
- 終わったら、ログを `<out>/<machine>-<時刻>.log` へ拾う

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

script を使えないとき (手で確かめるとき) は、同じことを 1 つずつ打てる (Windows の clone は `tr -d '\r'` で CR を落としてから渡す):

```sh
hc exec --on <machine> -i -- bash -l -s -- start < "@SKILL_DIR@/scripts/target.sh"         # STARTED <時刻> … / ADOPT <時刻> … / BUSY / NO_DOTFILES_SETUP
hc exec --on <machine> -i -- bash -l -s -- status <時刻> < "@SKILL_DIR@/scripts/target.sh"  # RC <終了コード> / RUNNING / GONE
hc exec --on <machine> -i -- bash -l -s -- log <時刻> < "@SKILL_DIR@/scripts/target.sh" > <手元のファイル>
```

### 線が切れるわけ (メモ)

- **手元の回線の変化**: 2026-12-11 に観測。Windows のハブから SSH 先へ `hc exec --timeout 600 -- bash -lc '… ~/dotfiles/setup --self-update --update …'`
  を流している途中で、手元の接続元の IP が変わり (向こうの sshd のログで同じ鍵の接続元が変わった)、`lost the line to <machine> during the call`
  (終了コード 5) が返って出力は全部失われた。setup は向こうで動き続け、約 390 秒後に終わっていた
- **hc の core の立て直し**: herdr-core の版が上がって core を立て直す (`hc update` は古い core を立て直す) と、その間の線は切れる。
  setup が herdr-core を更新するなら、自分を流している線を自分で切ることになる
- どちらも向こうの setup は止めない (切り離して起こせば、user の manager の止まらない限り続く)。`hc exec` の `--timeout` の上限は
  600 秒で、それより長い setup も 1 本では待てない

## 3. 状態と備考を決める

出力 (ローカルと Windows はコマンドの出力、hc の接続先の Linux / WSL / macOS は `local_log` のファイル) と終了コードで決める。

### 状態

- **✔ 成功**: 終了コード 0 で、出力に警告もスキップも無い
- **⚠ 警告あり**: 適用は済んだが、警告・一部のスキップがある (Windows で終了コード 1 で、稼働中のプロセスによる更新のスキップや
  一部の clone の未更新の警告だけ・Linux / WSL / macOS で終了コード 0 だが「警告のまとめ」が出た、など)
- **✗ 失敗**: コマンドの失敗・例外での停止・runner を起こせない (Windows の終了コード 2 や手順の失敗、Linux / WSL / macOS の
  終了コードが 0 でない)・タイムアウト (`result: timeout`。備考に「タイムアウト (向こうで動いているかもしれない)」と `remote_log`
  のパス)・`result: gone` (備考に「向こうで終了コードを書かずに止まった」と `remote_log` のパス)
- **スキップ**: `state` が `connected` でない・`hc` が無い・`NO_DOTFILES_SETUP` (`result: skip`)・OS を判定できない

### 進めた commit

`--self-update` の出力から、repo (clone) ごとに進めた commit の数と SHA の範囲を拾う。進めていなければ「最新」。

### 備考・要手動対応

出力に出た次のことを漏れなく拾う。どのマシンで誰が何を打つかまで書く。

- `dotfiles.ps1` の更新に伴う PowerShell の再起動の案内 (「新しい PowerShell を開く」)
- 稼働中のプロセス (`claude`・`agy`・`codex`・`herdr-app`・`ntn` など) による更新のスキップと、再起動の後の再適用の案内
- 未 commit の変更・detached HEAD・fast-forward できない・upstream が無い、による clone の更新のスキップ
- `!! 取得 (fetch) に失敗しました` (clone のパスを添える。dotfiles-private・agent-skills-private などの private な repo が多い):
  - 続く行の案内 (`gh auth status と ssh -T git@github.com で確かめてください` など) も添える
  - gh のログインが切れている (`HTTP 401`・`gh の資格情報では取れず` が出る、そのマシンで `gh auth status` が 401) なら、そのマシンで
    人が `gh auth refresh -h github.com` を打つよう案内する (hc の接続先なら `hc run --on <machine>` の端末か SSH で。ブラウザでの
    認可が要るので、エージェントは代わりに打たない)
- `<…>/flake.nix は前の雛形から作られています` (ローカル flake が前の雛形)・`ローカル flake が dotfiles-private の nix/ を読んでいません`:
  そのマシンで `references/local-flake-migrate.md` (この skill の隣。値を引き継いで今の雛形へ移す。書き換える前に差分を見せて確認を取る)
  の手順を流すよう案内する。適用の流れの中では移さない (確認の要る手順なので、表に載せて止める)
- `手順 5: ~/.config/mise/config.toml の [tools] に、setup が書かない名前が残っている` と、次の行の名前: そのマシンで手で消すよう
  案内する (残っていると mise の shim が PATH の先頭に居座り、Nix 側にもある道具で Nix 側が使われない)
- plugin:
  - `plugin を入れられませんでした: <plugin>@<marketplace>`: 続く行の案内 (`claude plugin marketplace update <marketplace>` の後に
    `~/dotfiles/setup --steps bootstrap-claude-plugins`) を添える
  - `Claude Code を再起動すると有効になります`: そのマシンで動いている Claude Code を起こし直すと新しい plugin・skill・設定が効く、と書く
- UAC (管理者への昇格) や設定ファイルの衝突など、手で対応する要がある手順
- タイムアウトした台: 向こうのログのパス (`remote_log`) と、拾い方
  (`hc exec --on <machine> -i -- bash -l -s -- status <時刻> < "@SKILL_DIR@/scripts/target.sh"` で終わったかを見て、`log <時刻>` で拾う)
- `lost_line` が 1 以上: 「線が N 回切れた (待ち直してログを拾った)」。`started` が `adopted`: 「前に起こした setup (<時刻>) の結果」
