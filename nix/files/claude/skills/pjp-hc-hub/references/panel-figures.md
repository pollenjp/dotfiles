# panel の図 (SVG と marks の動き) で説明する

panel で状況・流れ・手順・比べる案・ユーザーにしてほしいことを説明するときは、**まず図で描く**。文は、図の上の「いま」・図の下の 1 行
(caption)・図に描けないこと (条件・例外・写して打つコマンド) に留める (ユーザーの決まり)。欄は `panel.md` の「欄」、書いて出す手も
`panel.md`。図を会話のチケットにも残す手は、足し分の skill `pjp-hc-hub-private` (skill の一覧にあれば)。

## 図にするもの・文で足りるもの

| 見せるもの | 形 |
| --- | --- |
| ユーザーにしてほしいこと (どこを見て何を押すか) | 手順ごとに 1 枚 (雛形 act)。押す所に番号 ① ② と pulse |
| 状況 (何と何がどうつながり、どこで止まっているか) | 登場物の箱と通り道 (雛形 act から、ユーザーがする所を消す) |
| 流れ・届く道筋 | 段を上から並べる (雛形 route)。いまの段を色で分ける |
| 比べる案・前と後 | 左右に並べる (雛形 compare)。案の名前と並びは問いの選択肢と同じ (推す案が左) |
| 子の進み具合・PR | 図にしない。進み具合の木 (`panel.md` の「チケット・進み具合・PR」) |
| 箇条書きの複雑な項目 (流れ・前と後・分岐・3 つ以上がかかわる) | 項目の下のミニ絵 (下の「ミニ絵」)。1 回の書き直しで 3 枚まで |
| 場面を順に流す説明・押して見比べる見本 | panel には出せない (panel の図は静止画)。scratchpad に 1 ファイルの HTML で作り、「いま」に場所を 1 行書く (SKILL.md の 6. の表) |

文 (markdown の節) で書くもの:

- 1〜3 行で済む知らせ (木の行と段も進める)・その往復だけの一時の知らせ・登場物が 2 つ以下で流れも順番も無いこと
- 写して使うコマンドとパス (code の span)、押して開くリンク (SVG の字は選べず押せない)

markdown の節は見出しの項目 5 つまで (詳細はそれぞれ 1〜3 行)。超える中身は図にするか、scratchpad のファイルに書いて場所を 1 行書く。

### 箇条書きの形

太字の短い名詞句を親の項目にし、詳細は空白 2 つで一段下げて 1 行 1 文で書く。「いま」は見出しの項目 1〜3 つ、「図に描けないこと」は
3〜5 つ、詳細はそれぞれ 1〜3 行。`見出し: 詳細` を 1 行に詰めない。

```markdown
- **畳み方**
  - 下に動いているものが無いチケットは 1 行に畳む
  - 動いているチケットは開いて出す
```

### 手間の線

- 雛形を写して字・色・箱の数を替えて描ける図は、惜しまず描く。雛形から遠い形を一から描くのは、ユーザーが手を動かす手順のときと、
  2 往復以上続く話のときだけ (ほかは雛形の箱と線に言い換える)
- 1 つの話に図は 3 枚まで。手順が 4 つ以上なら、今と次の手順だけを開いて出し、済んだ手順の図は済んだ節にして下へ移す (`panel.md` の
  「済んだものを残す (小さく畳む)」)
- 描き直すのは図の中身が変わったときだけ。押す所が済んだだけなら pulse を外す。何度も替わる字 (件数・時刻) は、SVG に描かずに label の mark で置く

## 1 枚の形

- **登場物は箱**で、3 行: 名前 (13〜14 px・太字)・役目 (12 px)・今の状態 (11 px)。一番見てほしい登場物 (1 枚に 1 つ) を青にする
- **ユーザーがする所は黄の箱**: 1 行目にどの画面か、2 行目に番号と動作 (15 px・太字)。かかわる登場物へ点線を引き、pulse を重ねる。
  断る・取り消す操作は赤の箱
- **番号 ① ② ③ は手順の通し番号**。図・節の title・問いの選択肢・返答の文で同じ番号を使う (title の例「R1 中継を通して承認する (① ②)」)
- **依頼やデータの通り道は線と flow の点**。線は灰 (2 px)、線の上に小さくラベル (10 px)。使わない道・通らない箱は灰の点線と灰の字に
  し、「通らない」と書く
- **「見ること」の箱**を入れる: ユーザーが見て確かめる所と、済んだら次に起きること (2〜3 行)。結果が分かれるなら、行の色で分ける (緑 =
  思ったとおり・赤 = 違った)
- 手順ごとに 1 枚。どこを見て押すかの図は、画面の並びどおりに箱を置く
- caption は 1 行で「誰が何をして、何がどこへ行くか」(リンクは書かない)。凡例は描かない (要れば下端に 1 行)

## 色 (暗い theme)

| 役割 | 塗り | 枠 | 字 |
| --- | --- | --- | --- |
| 図の地 (全面の最初の rect) | `#1e2228` | なし | なし |
| ふつうの登場物 | `#2c323c` | `#5c6370` 1 px | 名前・役目 `#d7dae0`、補足 `#9aa2ae` |
| いま見る所 (主役・推す案) | `#263445` | `#61afef` 2 px | 名前 `#61afef` |
| ユーザーがする所 | `#3a3222` | `#e5c07b` 1.5 px | 場所 `#e5c07b`、動作 `#f2e6d2` |
| 済んだ・良い | `#26352a` | `#98c379` 1.5 px | `#98c379`、強める字 `#e3f0da` |
| 危ない・断る・違った | `#3a2427` | `#e06c75` 1.5 px | `#e06c75`、強める字 `#f2d0d3` |
| 使わない・通らない | `#23272e` | `#5c6370` 点線 (`stroke-dasharray="5 4"`) | `#7f8794` |
| 見ること・注記の箱・入れ物 | `#23272e` | `#3e4451` (入れ物は `#5c6370`) | 見出し `#d7dae0`、項目 `#9aa2ae` |
| 通り道の線・区切りの線 | なし | `#5c6370` 2 px (区切りは `#3e4451` 1 px) | ラベル `#9aa2ae` |
| 別の道 (くぐる道・回り道) | なし | `#d19a66` 2 px | `#d19a66` |

- 箱の 3 行目は字の色で状態を見せてよい: 気をつける `#e5c07b`・済んだ `#98c379`・止まった `#e06c75`
- marks の color は 6 桁の `#rrggbb` で書く (pulse は重ねる枠と同じ色、flow は下の「動きの置き方 (marks)」の色)。theme の名前は theme で色が
  変わって SVG と食い違い、桁を間違えると mod の既定の色になる

## 動きの置き方 (marks)

panel で動くのは marks だけ (SVG の中の CSS・SMIL・JS は動かない)。意味のある所にだけ付け、流れもユーザーがする所も無い図は marks を空にする。
要素は `kind` (下の 4 つ) と種類ごとの欄を持ち、座標は節の width・height と同じ、表に出る大きさの px。

- **flow** (一方向に流れる点): 通り道の線と同じ `x1`,`y1` → `x2`,`y2`。線は**横か縦の 40〜60 px** に置く (点は大きな輪の弧を走るので、
  長い線や斜めの線では外れて欠け、短いと 1 つも見えない間ができる)。長い通り道は flow を 40〜60 px ずつに割って端をつなぎ、斜めは
  横と縦に分ける。`speed` は 32 (px/s)、`color` は主役へ向かう道なら `#61afef` (線は灰のまま)、くぐる道なら線と同じ `#d19a66`
- **pulse** (点滅する枠): ユーザーがする所の箱の rect と同じ `x`・`y`・`w`・`h`・`radius` (rx) と枠の色。1 枚に 2 つまで、今の番の手順の
  図だけに付け、済んだら外す。主役や推す案には付けない
- **dot** (行って戻る点): 問い合わせと返事のような行き来 (`x1`,`y1` ↔ `x2`,`y2`、点の大きさは `size`)。向きのある流れは flow
- **period はミリ秒** (pulse・dot の 1 往復。雛形は 1600)。秒で `1.6` と書かない (100〜86400000 の外は mod が端の値にし、`pjp hub bake` が
  `!!` で知らせる)
- **label** (字): SVG を描き直さずに替えたい字。背景の無い字を重ねるだけで、下の SVG の字は隠れないので、替える字は初めから SVG に
  描かずに label で置く。`text` は字、`size` は字の大きさ、`x`,`y` は字の左上 (SVG の text の y は字の下の線)

## 大きさと字

大きさと字の px は、表に出る大きさ (SVG の viewBox の単位) で書く。

- 幅は **460** (ペインの幅に合わせて縮むので、広く描くほど字が小さくなる)、高さは 220〜360 (まとめのペインの 1 画面に収める)
- 字: 名前 13〜14 (入れ物の中の部品は 12)・役目 12・状態と補足 11・線のラベル 10・ユーザーの動作 15 (太字)。**10 px より小さくしない**。
  ユーザーは図を押して小窓で大きく見られるが、それを当てにして細かく描き込まない
- 1 行の長さ: 幅 120 の箱で、12 px の行は全角 9 字まで。長い名前は短く言い換える
- 外周の余白は 6〜14 px、箱の間は 40〜60 px。座標は整数、箱の中の字は `text-anchor="middle"` で中央
- font-family は雛形のまま (`'Yu Gothic UI', 'Meiryo UI', Meiryo, 'Segoe UI', sans-serif`。名前を引用符で囲まないと、日本語を混ぜた行の
  字体が替わる)。`\` は `¥` の形で出るので、図の中のパスは `/` で書く

## 細かさ (SVG の根の width・height)

SVG の根の width・height は、表に出る大きさ (viewBox) の **4 倍** にする (herdr-app は根の大きさの 2 倍で 1 回だけ絵にして引き伸ばすので、
小さいと小窓や広いペインでにじむ)。座標・字・地の rect・marks は viewBox の単位のまま。

```xml
<svg xmlns="http://www.w3.org/2000/svg" width="1840" height="1200" viewBox="0 0 460 300" …>   <!-- image の節 (width 460・height 300) -->
<svg xmlns="http://www.w3.org/2000/svg" width="800" height="320" viewBox="0 0 200 80" …>      <!-- ミニ絵 -->
```

雛形を写せば 4 倍になっている。粗い図は、根の 2 つの数だけを直す (viewBox が無ければ足す)。

## 図を載せる

1. SVG を `<scratchpad>\hub-panel\fig\<名前>.svg` に書く (名前は中身で付ける。`r1-approve.svg` など。同じ名前で描き直してよい)
2. 節の `src` に `fig/<名前>.svg` (`/` で区切る)、`width`・`height` に viewBox と同じ数を書いて push する
3. 書いた SVG が XML として読めるかを見る: `[xml](Get-Content -Raw '<SVG>') | Out-Null` (文の中の `<`・`&` は `&lt;`・`&amp;`)

panel の外 (HTML・ほかの文書) で図を動かして見せるなら、`pjp hub bake '<正本>' <節の id>… --out '<scratchpad>\baked'` で、marks を CSS の
動きに焼いた写しを作る (ミニ絵の図のパス `fig/mini-<名前>.svg` を渡すと、焼かずに写す)。`!!` の行 (焼けない mark・色・period・縦横の比・
粗い図・小さい字・形の多いミニ絵) は panel の図のずれでもあるので、正本か SVG を直す。`note:` は知らせだけ。写しは panel に載せない。

## 雛形

| ファイル | 形 | 場面 |
| --- | --- | --- |
| `@SKILL_DIR@/assets/panel/act.svg` | ユーザーがする所 ① ②・登場物 3 つと通り道・見ること (460×300) | 手順・確かめの手・状況 |
| `@SKILL_DIR@/assets/panel/route.svg` | 段を上から 4 つ: 済んだ (緑)・あなたの番 (黄 ①)・まだ (灰)。右に誰がするか (460×352) | 届くまで・流れ |
| `@SKILL_DIR@/assets/panel/compare.svg` | 2 つの案を左右に並べ、下に結論を 1 行ずつ。推す案は左で青い枠 (460×240) | 比べる案・前と後 |
| `@SKILL_DIR@/assets/panel/mini-flow.svg`・`mini-before-after.svg`・`mini-branch.svg` | ミニ絵の流れ・前と後・分かれる (200×80) | 箇条書きの複雑な項目の下 |
| `@SKILL_DIR@/assets/panel/sections.json` | 節の見本 (Q&A・木・メモ・いま・上の 3 枚の image の節と marks・ミニ絵の行・前の話。絵の行は付ける項目にだけ残す) | panel.json に写す |

1. 雛形の SVG を Read で読み、字を替える。要らない箱は、その箱へ向かう線ごと消し、要る箱は写して足す
2. 上の「図を載せる」で置き、sections.json から同じ形の節を写して id・title・src・caption を替える。箱や線を動かしたら marks の座標も
   同じに替える
3. 「確かめる」を流す

- sections.json の木はチケットのあるハブの形。チケットが無ければ、`panel.md` の「チケット・進み具合・PR」のとおりに直す
- route の段は 4 つまで (多ければまとめるか 2 枚に)。いまの段がユーザーの番でないときは、その段を青にして pulse は付けない
- compare の列の並びは問いの選択肢と同じ順。前と後なら左が前。3 案なら列の幅 140・左端 x = 8・160・312・区切りの線 x = 154・306

## ミニ絵 (箇条書きの項目の下の小さな図)

markdown の節・Q&A の答え・メモの詳細の箇条書きで、複雑な項目 (流れ・前と後・分岐・3 つ以上がかかわる) の下に出す。文で足りる項目には
付けない。1 回の書き直しで 3 枚まで (問いの body と図の caption には書けない)。

```markdown
- **畳み方**
  - 動くものが無いチケットは 1 行に畳む
  ![畳む前と後](fig/mini-fold.svg)
- **データ**
  - 新しい節の type work
```

- 絵の行は、項目の詳細の最後の行のすぐ後ろに、絵だけの行で書く。後ろは次の見出しの項目にする (続きの文を置くと、左の端の別の文に
  なる)。パスに空白と括弧、説明に `]` を入れない
- パスは `fig/mini-<名前>.svg` (絶対パス・`..`・URL は「ミニ絵を出せない」と出る)。SVG を先に書いてから、正本に絵の行を書く
- 説明の字はミニ絵の下に出ず、押したときの小窓に出る。図の中の字だけで分かるように描く。marks は付けられない
- 大きさは 200×80 だけ (根は 800×320)。panel がペインの幅いっぱいまで大きく出す
- 箱は 3 つまで、字は箱ごとに 2 行 (全体で 6 行) まで、箱の字は全角 8 字 (半角は 2 字で 1 字) まで。超えるなら image の節の図にする

| ファイル | 形 | 箱の字の上限 (全角) |
| --- | --- | --- |
| `@SKILL_DIR@/assets/panel/mini-flow.svg` | 段 A → 段 B → 段 C (済んだ = 緑・いま = 青・まだ = 灰) | 名前 4 字・状態 5 字 |
| `@SKILL_DIR@/assets/panel/mini-before-after.svg` | 前 (左・灰) → 後 (右・青) | 名前 7 字・補足 8 字 |
| `@SKILL_DIR@/assets/panel/mini-branch.svg` | 1 つ (左・青) が 2 つ (右・灰) に分かれる | 左 5 字・右 7 字 |

描いた後、箱ごとの字数が表の上限に収まるかを数え、`pjp hub bake '<正本>' fig/mini-<名前>.svg --out '<scratchpad>\bake-check'` の `!!` の行を
見て直す (bake は箱からのはみ出しを見ない)。箱を足した・動かしたときは、絵にして Read で見る (字が箱からはみ出さないか、矢印が届くか)。
Windows では headless Edge で撮る (Edge も GUI の exe なので pipeline に流す。png は panel のフォルダの外の scratchpad に書く):

```powershell
$edge = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe').'(default)'
$ud = Join-Path $env:TEMP "pjp-mini-edge-$PID"   # 使い捨ての profile (ユーザーの Edge に触らない)
& $edge --headless --disable-gpu --hide-scrollbars --no-first-run --no-default-browser-check "--user-data-dir=$ud" --window-size=800,320 --force-device-scale-factor=1 '--screenshot=<png の絶対パス>' ([uri]'<ミニ絵の SVG の絶対パス>').AbsoluteUri 2>$null | Out-Null
Remove-Item -Recurse -Force $ud -ErrorAction SilentlyContinue
```

## 確かめる

1. XML として読めるか (上の「図を載せる」の 3.)。JSON は push が見る
2. marks が図の箱と線に合っているか (下の script の `ずれ` の行を、出たわけのとおりに直す)
3. shot で見る (下の「見た目を確かめる」)。点が線に沿って動くか、点滅の枠が箱に重なるか、字が箱からはみ出さないか

```powershell
# 埋めるもの: <SVG の絶対パス>・<panel.json の絶対パス>・<節の id>
$fine = 4   # 根の width・height は viewBox の何倍か (「細かさ」)
$svg = [xml](Get-Content -Raw '<SVG の絶対パス>')
$sec = @((Get-Content -Raw '<panel.json の絶対パス>' | ConvertFrom-Json).sections | Where-Object { $_.id -eq '<節の id>' })[0]
$rects = @($svg.SelectNodes("//*[local-name()='rect']"))
$lines = @($svg.SelectNodes("//*[local-name()='line']"))
$root = $svg.DocumentElement
$w = $root.width; $h = $root.height
$vb = @("$($root.viewBox)".Trim() -split '[\s,]+')
if (-not $sec) { "ずれ  節 '<節の id>' が panel.json に無い" }
elseif ($vb.Count -ne 4 -or "$($vb[2])" -ne "$($sec.width)" -or "$($vb[3])" -ne "$($sec.height)") {
  "ずれ  viewBox: SVG '$($root.viewBox)' / 節 $($sec.width)x$($sec.height) (viewBox は 0 0 <節の width> <節の height>)" }
elseif ("$w" -ne "$($fine * $sec.width)" -or "$h" -ne "$($fine * $sec.height)") {
  "ずれ  細かさ: 根 ${w}x$h / 節の $fine 倍 $($fine * $sec.width)x$($fine * $sec.height) (「細かさ」)" }
else { "ok    大きさ 節 $($sec.width)x$($sec.height)・根 ${w}x$h" }
$on = { param($l, $px, $py)   # 点 (px, py) が線 l の上 (0.5 px まで) にあるか
  $ax = [double]$l.x1; $ay = [double]$l.y1; $dx = [double]$l.x2 - $ax; $dy = [double]$l.y2 - $ay
  $dd = $dx * $dx + $dy * $dy
  if ($dd -eq 0) { return $false }
  $t = (($px - $ax) * $dx + ($py - $ay) * $dy) / $dd
  ($t -ge -0.001) -and ($t -le 1.001) -and ([math]::Abs($dx * ($py - $ay) - $dy * ($px - $ax)) / [math]::Sqrt($dd) -le 0.5) }
foreach ($m in $sec.marks) {
  # dotfiles-ref.LINT.IfChange(marks-period)
  if (($m.kind -in @('pulse', 'dot')) -and ($null -ne $m.period)) {   # period はミリ秒で 100〜86400000 (「動きの置き方」)
    $p = $m.period -as [double]
    if ($null -eq $p -or $p -lt 100 -or $p -gt 86400000) { "ずれ  $($m.kind) の period $($m.period): ミリ秒で 100〜86400000 にする (秒で書いていないか)" }
  }
  if (($m.kind -eq 'flow') -and ($null -ne $m.speed)) {   # speed は 0 より大きい px/s
    $s = $m.speed -as [double]
    if ($null -eq $s -or $s -le 0) { "ずれ  flow の speed $($m.speed): 0 より大きい px/s にする (手本は 32)" }
  }
  # dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-hub-panel/main.js:marks-period, nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/bake.rs:marks-period)
  # dotfiles-ref.LINT.IfChange(marks-color)
  if (($null -ne $m.color) -and (($m.color -isnot [string]) -or ($m.color -match '^#' -and $m.color -notmatch '^#([0-9a-fA-F]{3}|[0-9a-fA-F]{4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$'))) {
    "ずれ  $($m.kind) の color $($m.color): #rrggbb で書く" }
  # dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-hub-panel/main.js:marks-color, nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/bake.rs:marks-color)
  if ($m.kind -eq 'pulse') {
    $hit = @($rects | Where-Object { [double]$_.x -eq $m.x -and [double]$_.y -eq $m.y -and [double]$_.width -eq $m.w -and [double]$_.height -eq $m.h })
    $r = if ($null -ne $m.radius) { [double]$m.radius } else { 8 }   # mod は radius が無ければ 8
    $why = if (-not $hit) { '同じ x・y・幅・高さの rect が無い' }
           elseif ([double]$hit[0].rx -ne $r) { "radius ($r) が rect の rx ($($hit[0].rx)) と違う" }
           elseif ($hit[0].stroke -ne $m.color) { "color ($($m.color)) が rect の枠の色 ($($hit[0].stroke)) と違う" }
    if ($why) { "ずれ  pulse $($m.x),$($m.y) $($m.w)x$($m.h): $why" } else { "ok    pulse $($m.x),$($m.y) $($m.w)x$($m.h)" }
  } elseif ($m.kind -eq 'flow') {
    $len = [math]::Round([math]::Sqrt([math]::Pow($m.x2 - $m.x1, 2) + [math]::Pow($m.y2 - $m.y1, 2)))
    $why = if (-not ($lines | Where-Object { (& $on $_ $m.x1 $m.y1) -and (& $on $_ $m.x2 $m.y2) })) { '線の上に無い' }
           elseif ($m.x1 -ne $m.x2 -and $m.y1 -ne $m.y2) { '斜め (横と縦の線に分ける)' }
           elseif ($len -gt 60) { "$len px (60 px までに割って並べる)" }
           elseif ($len -lt 40) { "$len px (箱の間を 40 px 以上にする)" }
    if ($why) { "ずれ  flow $($m.x1),$($m.y1) -> $($m.x2),$($m.y2): $why" } else { "ok    flow $($m.x1),$($m.y1) -> $($m.x2),$($m.y2)" }
  }
}
```

## 見た目を確かめる

`herdr-app shot` は、窓に今出ている space とタブしか撮らない。ユーザーの画面は切り替えず、`herdr-app ls | Out-String` でこの会話の端末の
space と tab の id を引き、`herdr-app status` の `space`・`tab` がそれになるまで裏 (run_in_background) で待って撮る:

```powershell
# <space>・<tab>: この会話の端末の space と tab の id。<dir>: 撮る先 (scratchpad の、panel のフォルダの外)
$deadline = (Get-Date).AddMinutes(40); $done = $false
while (-not $done -and (Get-Date) -lt $deadline) {
  $s = herdr-app status | ConvertFrom-Json
  if ($s.space -ne '<space>' -or $s.tab -ne '<tab>') { Start-Sleep -Seconds 2; continue }
  Start-Sleep -Milliseconds 1200; herdr-app shot '<dir>\panel-a.png' | Out-Null
  Start-Sleep -Milliseconds 500; herdr-app shot '<dir>\panel-b.png' | Out-Null
  $s = herdr-app status | ConvertFrom-Json
  if ($s.space -eq '<space>' -and $s.tab -eq '<tab>') { $done = $true }
  else { Remove-Item '<dir>\panel-a.png', '<dir>\panel-b.png' }   # 撮る間に窓が替わった。見ずに消して待ち直す
}
if ($done) { '撮った: <dir>\panel-a.png・panel-b.png' } else { '40 分のうちに、この会話の tab が窓に出なかった' }
```

- 終わったら 2 枚を Read で見る。動きは 2 枚の同じ所を見比べる。別の会話が写った絵は見ずに消す
- `shot` にはいつも撮る先を渡す (省くとハブの中に書く)
- ユーザーの画面で、ポインタやキーの自動操作 (スクロール・押すなど) はしない。狭いペインで中身がはみ出したら、確かめたい節を上に寄せて
  撮り直す
- `herdr-app check` は mod を直したときだけ
