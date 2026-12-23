# panel.json を書く手の雛形 (PowerShell)

Q&A・メモの項目を足す、押した印を拾う、段を済にする手。`<…>` を埋めて流す。

書く手はどれも「始めの塊」+ 足す塊 +「終わりの塊」を 1 つの call にまとめて流す (`$panel`・`$ids`・`$now` を受け渡すため)。先に「押した印を
拾う」を流し、拾った answer があれば処理してから書く (`panel-steps.md` の「段を押した印」)。Write や Edit で書くときも、始めの塊の `印:` の行に
出た id の節と項目を書かない。

## 始めの塊・終わりの塊

```powershell
# 始めの塊: 正本を読み、× の印の付いた節と、Q&A・メモの項目を外す (id は大文字小文字を区別する。id の無いものは残す)
$sp = '<scratchpad>'
$file = Join-Path $sp 'hub-panel\panel.json'
$ids = @((pjp hub panel marks --scratchpad $sp | Out-String | ConvertFrom-Json).dismissed | ForEach-Object { $_.id })
"印: $($ids -join ', ')"
$panel = Get-Content -Raw -LiteralPath $file | ConvertFrom-Json
$panel.sections = @($panel.sections | Where-Object { -not $_.id -or $_.id -cnotin $ids })
foreach ($s in $panel.sections) {
    if ($s.type -in 'qa', 'memo' -and $null -ne $s.items) { $s.items = @($s.items | Where-Object { -not $_.id -or $_.id -cnotin $ids }) }
}
$now = Get-Date
```

```powershell
# 終わりの塊: JSON として読めることを確かめてから書き、出す (書式の / は \/ と書く。素の / は culture の区切りに替わる)
$panel | Add-Member -NotePropertyName updated -NotePropertyValue $now.ToString('MM\/dd HH:mm') -Force
$json = $panel | ConvertTo-Json -Depth 20
[System.Text.Json.JsonDocument]::Parse($json).Dispose()   # 読めなければ例外で止まり、書かない
Set-Content -LiteralPath $file -Value $json -Encoding utf8NoBOM
pjp hub panel push --scratchpad $sp | Out-String
if ($LASTEXITCODE -ne 0) { throw 'panel.json の欄に誤りか、出せない所がある (上の行を直す)' }
```

## 項目を足す (Q&A)

足す塊。Q&A の節が無ければ `<新しい節の id>` で作って一番上に置く (Q&A の節に × が付いていなければ `qa`、付いた後は `qa-2`・`qa-3` と、
その会話でまだ使っていない id)。

```powershell
$a = @'
- **見出しの項目**
  - 詳細 (1 文)
'@
$qa = @($panel.sections | Where-Object { $_.type -eq 'qa' })[0]
if (-not $qa) { $qa = [pscustomobject][ordered]@{ type = 'qa'; id = '<新しい節の id>'; title = 'Q&A'; items = @() } }
if ($null -eq $qa.items) { $qa | Add-Member -NotePropertyName items -NotePropertyValue @() -Force }
$base = 'qa-' + $now.ToString('MMdd-HHmm'); $used = @($qa.items | ForEach-Object { $_.id }) + $ids
$id = $base; $n = 2; while ($id -cin $used) { $id = "$base-$n"; $n++ }
foreach ($it in @($qa.items)) { $it | Add-Member -NotePropertyName open -NotePropertyValue $false -Force }
$qa.items = @([pscustomobject][ordered]@{ id = $id; q = '<問いの要旨>'; at = $now.ToString('MM\/dd HH:mm'); a = $a.Trim(); open = $true }) + @($qa.items)
$panel.sections = @($qa) + @($panel.sections | Where-Object { $_.type -ne 'qa' })
"足した: $id"
```

「調べている」の項目に答えを書くときは、`$base = …` から `$panel.sections = …` の前までを次に替え、末尾の `"足した: $id"` を消す (`<項目の id>` は足したときに出た id。
× で外れていたら新しい項目として足す):

```powershell
if (@($qa.items | Where-Object { $_.id -ceq '<項目の id>' }).Count -eq 0) { throw '項目が無い (× で外れた)。新しい項目として足す' }
$qa.items | Where-Object { $_.id -ceq '<項目の id>' } | ForEach-Object { $_.a = $a.Trim() }
```

### 追いの問い

前の項目への追いの問い (`pjp-hc-hub-panel-qa` の「追いの問い」) は、同じ項目の `a` の末尾に書き足す。`$base = …` から
`$panel.sections = …` の前までを次に替え、末尾の `"足した: $id"` を消す (`$a` には、見出しの項目の下に置く分だけを書く。一段下げは雛形が付ける)。

```powershell
$fid = '<項目の id>'; $fq = '<追いの問いの要旨>'
$it = @($qa.items | Where-Object { $_.id -ceq $fid })[0]
if (-not $it) { throw "$fid が無い (× で外れた)。新しい項目として足す" }
$body = ($a.Trim() -split "`r?`n" | ForEach-Object { '  ' + $_ }) -join "`n"
$it.a = $it.a.TrimEnd() + "`n- **追いの問い ($($now.ToString('MM\/dd HH:mm'))): $fq**`n" + $body
foreach ($x in @($qa.items)) { $x | Add-Member -NotePropertyName open -NotePropertyValue ($x.id -ceq $fid) -Force }
$qa.items = @($it) + @($qa.items | Where-Object { $_.id -cne $fid })
"書き足した: $fid"
```

調べている間の追いの問い (`$a` を `- **調べている**` と 1 文にして書いたもの) の答えを書くときは、`$it.a = $it.a.TrimEnd() + …` の
`$it.a.TrimEnd()` を `$it.a.Substring(0, $it.a.LastIndexOf('- **追いの問い (')).TrimEnd()` に替える。

## 項目を足す (メモ)

足す塊。`<新しい節の id>` は、メモの節に × が付いていなければ `memo`、付いた後は `memo-2`・`memo-3`。

```powershell
$label = '<何の情報か>'; $value = '<パスや URL や値 (無ければ空の字)>'; $detail = ''
$memo = @($panel.sections | Where-Object { $_.type -eq 'memo' })[0]
if (-not $memo) { $memo = [pscustomobject][ordered]@{ type = 'memo'; id = '<新しい節の id>'; title = 'メモ'; items = @() } }
if ($null -eq $memo.items) { $memo | Add-Member -NotePropertyName items -NotePropertyValue @() -Force }
$base = 'memo-' + $now.ToString('MMdd-HHmm'); $used = @($memo.items | ForEach-Object { $_.id }) + $ids
$id = $base; $n = 2; while ($id -cin $used) { $id = "$base-$n"; $n++ }
$item = [ordered]@{ id = $id; label = $label; at = $now.ToString('MM\/dd HH:mm') }
if ($value.Trim()) { $item.value = $value.Trim() }
if ($detail.Trim()) { $item.detail = $detail.Trim(); $item.open = $false }
$memo.items = @([pscustomobject]$item) + @($memo.items)
# 進み具合の木のすぐ下 (無ければ Q&A の下、それも無ければ先頭) に置く
$rest = @($panel.sections | Where-Object { $_.type -ne 'memo' })
$at = [array]::FindLastIndex([object[]]$rest, [Predicate[object]] { param($s) $s.type -eq 'work' })
if ($at -lt 0) { $at = [array]::FindLastIndex([object[]]$rest, [Predicate[object]] { param($s) $s.type -eq 'qa' }) }
$panel.sections = @($rest | Select-Object -First ($at + 1)) + @($memo) + @($rest | Select-Object -Skip ($at + 1))
"足した: $id"
```

## 押した印を拾う

読むだけ (正本も印のファイルも書かない)。出た answer を `panel-steps.md` の「届いたら」のとおり処理する。

<!-- dotfiles-ref.LINT.IfChange(merge-answer) -->
```powershell
$sp = '<scratchpad>'
$panel = Get-Content -Raw -LiteralPath (Join-Path $sp 'hub-panel\panel.json') | ConvertFrom-Json
$pressed = @((pjp hub panel marks --scratchpad $sp | Out-String | ConvertFrom-Json).pressed | Where-Object { $_ -and $_.sent -ne $true })
# 行 $r と、その下 (深さを問わず) の open の PR の id を、木の順に重ねずに $ids へ足す (draft と、answer に入れられない字の id は数えない)
function Add-OpenPrIds($r, $ids) {
    if (-not $r) { return }
    $id = "$($r.id)".Trim()
    if ("$($r.kind)".Trim().ToLowerInvariant() -ceq 'pr' -and "$($r.state)".Trim().ToLowerInvariant() -ceq 'open' -and $id -ne '' -and
        $id -notmatch '[\x00-\x1f\x7f\x85\u2028\u2029''"\u2018-\u201e`$]' -and -not $ids.Contains($id)) { $ids.Add($id) }
    foreach ($c in @($r.children)) { Add-OpenPrIds $c $ids }
}
# 段の answer。answer の無い active の段 merge は、mod と同じく下の open の PR から作る (作れなければ $null)
function Get-StepAnswer($r, $st) {
    if ($st.answer -is [string] -and $st.answer.Trim() -ne '' -and $st.answer -notmatch '[\x00-\x1f\x7f\x85\u2028\u2029]') { return $st.answer }
    if ("$($st.label)".Trim().ToLowerInvariant() -cne 'merge' -or $st.state -cne 'active') { return $null }
    $ids = [System.Collections.Generic.List[string]]::new()
    Add-OpenPrIds $r $ids
    if ($ids.Count -eq 0) { return $null }
    return "$($ids -join '・') -> merge して"
}
# 送っていない印ごとに、同じ id の work の節の木 (深さを問わず) から、label と answer の同じ段を探す
$hits = @()
foreach ($m in $pressed) {
    $queue = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in @($panel.sections | Where-Object { $_ -and $_.type -eq 'work' -and $_.id -ceq $m.section })) { foreach ($r in @($s.rows)) { if ($r) { $queue.Enqueue($r) } } }
    while ($queue.Count -gt 0) {
        $r = $queue.Dequeue()
        if (@(@($r.steps) | Where-Object { $_ -and "$($_.label)" -ceq $m.label -and (Get-StepAnswer $r $_) -ceq $m.answer }).Count -gt 0) {
            if ($hits -cnotcontains $m.answer) { $hits += $m.answer }
            break
        }
        foreach ($c in @($r.children)) { if ($c) { $queue.Enqueue($c) } }
    }
}
"押した印 (送っていない): $($hits.Count) 件"
$hits | ForEach-Object { "  $_" }
```
<!-- dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-hub-panel/merge-step.js:merge-answer) -->

## 段を済にする

始めの塊の `$panel = …` のすぐ後 (× の節を外す前) に置く。`$done` には、処理した answer (届いた字・拾った字・端末で言われた段の answer) を
1 つずつ一重引用符で書く。answer の無い merge の段の `… -> merge して` は入れない。止まったら (見つからない answer)、字を panel.json の段と
見比べる (この往復でもう済にした answer・段が無くなった answer も入れない)。

```powershell
$done = @('<処理した answer>')
$hit = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
$queue = [System.Collections.Generic.Queue[object]]::new()
foreach ($s in @($panel.sections | Where-Object { $_ -and $_.type -eq 'work' })) { foreach ($r in @($s.rows)) { if ($r) { $queue.Enqueue($r) } } }
while ($queue.Count -gt 0) {
    $r = $queue.Dequeue()
    foreach ($st in @($r.steps | Where-Object { $_ })) {
        $m = @(@($st.answer) + @($st.choices | ForEach-Object { $_.answer }) | Where-Object { $_ -is [string] -and $_ -cin $done })
        if ($m.Count -eq 0) { continue }
        $st | Add-Member -NotePropertyName state -NotePropertyValue 'done' -Force
        $st.PSObject.Properties.Remove('answer'); $st.PSObject.Properties.Remove('choices')
        $m | ForEach-Object { [void]$hit.Add($_) }
    }
    foreach ($c in @($r.children)) { if ($c) { $queue.Enqueue($c) } }
}
$miss = @($done | Where-Object { -not $hit.Contains($_) })
if ($miss.Count -gt 0) { throw "済にする段が見つからない answer: $($miss -join ' / ')" }
```
