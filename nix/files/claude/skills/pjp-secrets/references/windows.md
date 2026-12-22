<!-- @host: onePassword -->
# Windows で op を打つ (PowerShell)

SKILL.md の手順は bash の形 (`op --reason …`・`printf '%s' '<JSON>' | … -`・`</dev/null`・`jq`) で書いてある。Windows のエージェント
(Claude Code・Antigravity・Codex CLI) が PowerShell で打つときは、この形に読み替える。

## コマンドの名前

- 打つのは `op-reason` (`op-reason.exe`)。手順の `op --reason "<理由>" …` は `op-reason --reason "<理由>" …` と打つ
- 素の `op`・`op.exe` は打たない。素の op.exe は理由の窓を出さず、1Password の承認の画面だけが出る (ユーザーは何のための呼び出しかを
  見られない)
- Smart App Control が `op-reason.exe` を止めるホストでは、PATH の頭の `op-reason.ps1`・`op-reason.cmd` (置き場所の `powershell-entry`)
  が同じ名前 `op-reason` で動く
- 初めて使うなら、先に `op-reason --skill` (skill の一覧にあれば `op-reason`) を読む。理由の書き方・拒否と時間切れのあとにすること
- `pjp-op-env`・`pjp-op-ref` は Windows に無い (SKILL.md の「マシンの違い」の、無いときの行に従う)

## テンプレートを渡す (`item create`)

**パイプで JSON を流さない。** Windows PowerShell 5.1 は、ネイティブのコマンドへのパイプの頭に UTF-8 の BOM (EF BB BF) を付け、op が
`invalid JSON in piped input` で落ちる (BOM の出どころは `[Console]::InputEncoding`。`$OutputEncoding` を BOM 無しにしても消えない。
`Get-Content -Raw <file> | …` も同じ)。PowerShell 7 も `$OutputEncoding` の設定によっては付く。新しい op-reason は頭の BOM を
落とすが、どの版でも通る下の形で打つ。

1. JSON (SKILL.md の雛形の JSON をそのまま) を、BOM 無しの UTF-8 で一時ファイルに書く
2. `--template=<ファイル>` で渡し、`-` は付けない
3. stdin を `NUL` にする (op は stdin が pipe・file・socket だとそこからもテンプレートを読む)。`cmd /d /c "… < NUL"` で打つ
4. 一時ファイルを消す (秘密は入っていないが、残さない)

API 認証情報の器 (出力から ID の参照を組む。jq の代わりに `ConvertFrom-Json`):

```powershell
$tpl = Join-Path $env:TEMP ('op-item-' + [guid]::NewGuid().ToString('N') + '.json')
[IO.File]::WriteAllText($tpl, '<雛形の JSON>', (New-Object System.Text.UTF8Encoding $false))
try {
  $out = cmd /d /c "op-reason --reason ""<理由>"" item create --vault ""<vault>"" --tags ai-agent --template=""$tpl"" --format json < NUL"
  if ($LASTEXITCODE -eq 0) { $item = ($out -join "`n") | ConvertFrom-Json; "op://$($item.vault.id)/$($item.id)/credential" }
} finally { Remove-Item -LiteralPath $tpl -ErrorAction SilentlyContinue }
```

パスワード・ログイン (`--generate-password` で生む。出力は生んだ値を含むので `> NUL` で捨てる):

```powershell
cmd /d /c "op-reason --reason ""<理由>"" item create --vault ""<vault>"" --tags ai-agent --template=""$tpl"" --generate-password=letters,digits,32 < NUL > NUL"
```

- 雛形の JSON は PowerShell の一重引用符 `'…'` に入れる (`$` が展開されない。`\n` は JSON の改行のまま op に届く)。説明に `'` を入れない
  のは bash の雛形と同じ
- `cmd /d /c "…"` の中の `""` は、PowerShell の文字列の中の `"` 1 つ。理由・vault・パスに `"` と `%` を入れない (cmd が `%…%` を展開する)
- 終了コードは `$LASTEXITCODE`。承認の窓が通らなかったときの扱いは SKILL.md の「理由と承認」のまま

## 既にある項目の欄を書き換える (`item edit`)

SKILL.md の `</dev/null` と `>/dev/null` は、`cmd /d /c "… < NUL > NUL"` にする:

```powershell
cmd /d /c "op-reason --reason ""<何のために何を書き換えるか>"" item edit <項目の ID> --vault <vault> ""username=<ユーザー名>"" --url ""<URL>"" < NUL > NUL"
```

URL などに `%` があって cmd を通せないときは、ユーザーにアプリで直してもらう (SKILL.md の「既にある項目の欄を書き換える」の最後の段)。

## stdin を読まないもの

`item list`・`item delete`・`whoami` などテンプレートを読まない呼び出しは、PowerShell からそのまま打ってよい:
`op-reason --reason "<理由>" item list --tags ai-agent`
<!-- @else -->
# Windows で op を打つ

このホストは 1Password を使わない (dotfiles のホストの設定)。
<!-- @end -->
