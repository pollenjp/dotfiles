# 線が切れた・script を使えない・ログを後で拾う (`run-one.md` の続き)

## Windows の接続先で線が切れたとき

`{"error":{"kind":"unavailable","message":"lost the line to <machine> during the call"}}` などが返り、出力が無いとき。向こうでは runner が
動き続けているかもしれない。すぐ流し直さず、終わるのを待ってから 1 回だけ流し直す (apply は何度流しても同じ所に落ち着く)。

1. `hc machine ls --json` で、その machine の `state` が `connected` に戻るのを 10 秒ほどごとに待つ
2. 向こうで runner (`dotfiles-win.exe`) と、それを起こす `Invoke-DotfilesSelfUpdate.ps1` の pwsh が動いていないかを 10 秒ほどごとに見る。
   `BUSY` の間は待ち、`IDLE` になったら `run-one.md` の適用のコマンドを打ち直す:

   ```sh
   hc exec --on <machine> -- pwsh -NoProfile -Command '$p = @(Get-Process dotfiles-win -ErrorAction SilentlyContinue) + @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq "pwsh.exe" -and $_.ProcessId -ne $PID -and $_.CommandLine -match "Invoke-DotfilesSelfUpdate" }); if ($p.Count) { "BUSY" } else { "IDLE" }'
   ```

3. 1 と 2 は合わせて 30 分ほどで打ち切り、状態を「✗ 失敗」、備考を「タイムアウト (線が切れた。向こうで動いているかもしれない)」にする。
   打ち直しの出力で状態と備考を決め、備考に「線が切れたので、終わるのを待って流し直した」と添える

## 手で起こす・見る・拾う

Linux / WSL / macOS の接続先で、`detached-apply.sh` を使えないときと、`result: timeout` の台のログを後で拾うとき。`<時刻>` は `started:` の行に
ある (Windows の clone は `tr -d '\r'` で CR を落としてから渡す):

```sh
hc exec --on <machine> -i -- bash -l -s -- start < "@SKILL_DIR@/scripts/target.sh"         # STARTED <時刻> … / ADOPT <時刻> … / BUSY / NO_DOTFILES_SETUP
hc exec --on <machine> -i -- bash -l -s -- status <時刻> < "@SKILL_DIR@/scripts/target.sh"  # RC <終了コード> / RUNNING / GONE
hc exec --on <machine> -i -- bash -l -s -- log <時刻> < "@SKILL_DIR@/scripts/target.sh" > <手元のファイル>
```
