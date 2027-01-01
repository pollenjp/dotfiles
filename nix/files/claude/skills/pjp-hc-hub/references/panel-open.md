# panel を開く・開き直す・困ったとき

ふだんの手は `panel.md`。ここは、開くときの行がいつもと違うとき、会話を立て直したとき、panel が変に見えるとき、道具が古いとき、ユーザーに
panel の動きを聞かれたとき、mod を直したいときに読む。

## 開く (まとめのペイン)

```text
pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'
```

道具が、使えるハブかを見て、初めの正本を書き (無いときだけ。title は space の名前、木の根にこの会話の行)、出し、端末を割って
まとめを左に開き、控え (`<scratchpad>\hub-panel-panes.json`) と label `pjp.panel` を付ける。もう開いていれば開かず、欠けた控えと
label だけを埋める。`--dry-run` は、することを出すだけ。

| 出た行 | すること |
| --- | --- |
| `panel は使わない: …` | 返答の文だけで進める |
| `panel のまとめを開いた …` | 最後の行「返答にも 1 行で書く: …」を返答に写す (scratchpad が消えても、会話の記録から引けるように) |
| `… もう開いている …`・`… 前の形 … 開き直す` | 何もしない (欠けた控えは道具が埋め、前の形は写しで開き直した)。問いのペインも閉じたと出て、答えていない問いがあれば `questions --open` |
| `会話のトップ (cc-pages): <URL>` | 返答に 1 行添える (ユーザーは cc-pages でも見られる) |
| `見ていない tab で割った …` | 出た `pjp hub panel refocus …` を裏で流す (下の「見ていない tab で開いたとき」) |
| `!!  正本 … を JSON として読めない` | 下の「「読めない」と出たら」で直して push |
| `!!  写し … が無いので …` | 上に出た誤りを直し、push が通ってから打ち直す |
| `!!  正本を出せなかった所がある …` | 下に続く行を読む。`誤り …` なら直して push し、打ち直す。`!! cc-pages …` だけなら、herdr-app には出ている |
| `!!  この端末のまとめは、別の panel.json で開いている` | 下の「開き直す・置き場所を移す」 |
| `panel のまとめを開いた控え … がある。生きているかは確かめられない` | 開かない (まとめを 2 つにしないため)。ユーザーから見えないと言われたら開き直す |
| `!!  まとめのペインを開けない …` | 返答の文だけで進める |
| `!!  まとめを端末の左へ移せない …` | まとめは端末の右にある (使える)。返答に 1 行添える。ユーザーはペインの上端のつまみのドラッグでも入れ替えられる |
| `!!  label pjp.panel を付けられない …` | 出た文のとおり `pjp mark panel '<正本の絶対パス>'` を打ち直す (付かないと、hook が開いていない会話とみる) |
| `!!  画面かキーボードの先が、開く前と違う …` | 同じ space・tab でキーボードだけが動いていれば、前のペインへ `herdr-app do pane.focus` で戻す。space か tab が替わっていれば何も打たず、返答に 1 行書く |

- 開いた後にペインの幅や並びがずれて見えても、ペインを入れ替えて直そうとしない。開き直す
- 開き忘れた会話には、ハブの雛形の hook が、最初の発言で開くコマンドを差し込み、ターンの終わりにこの会話で 1 回だけ続けさせる (知らせた
  hook は label `pjp.panel.nudged` に残り、二度知らせない)。言われたら開き、道具が断ったらそのまま終えてよい

### 見ていない tab で開いたとき (戻ったときのキーボード)

ユーザーが見ていない tab で割ると、割った tab の中のキーボードは panel に移り、ユーザーが戻ったときに panel にある。`refocus` を
Bash か PowerShell の run_in_background で流すと、ユーザーがこの会話の tab に来たときに、キーボードを端末へ 1 回戻す (60 分待つ。
`--minutes N` で替える):

```text
pjp hub panel refocus --scratchpad '<この会話の scratchpad の絶対パス>'
```

見ていない tab のペインには、自分で `pane.focus` を打たない (ユーザーの画面がその tab へ移りうる)。

## 置き場所

| もの | 置き場所 |
| --- | --- |
| 正本と図 | `<scratchpad>\hub-panel\panel.json` と `<scratchpad>\hub-panel\fig\` (ハブの会話だけが書く。`hub-panel\` にほかのファイルを置かない) |
| herdr-app の panel の写し | `<scratchpad>\hub-panel\herdr-app\panel.json` (道具だけが書き、mod が読む。誤りのある正本は写しにならない) |
| 印と開け閉めの覚え | 写しの隣の `panel.dismiss.json`・`panel.steps.json`・`panel.view.json` (panel だけが書く) |
| ペインの控え | `<scratchpad>\hub-panel-panes.json` (道具が書く): `file` (写し)・`source` (正本)・`terminal`・`terminalPane` (この端末のペイン)・`summary`・`questions` (ペインの ID)・`closing` (開き直すときに閉じる ID の並び) |
| 図の写しを作る先 (`pjp hub bake --out`) | scratchpad の、`hub-panel\` の外 (例 `<scratchpad>\baked\`。中に書くと正本の図を上書きする) |

図は herdr-app の home に置かない (道具が写す)。

## 開き直す・置き場所を移す

次のときは、古い問いとまとめを閉じてから、今の端末の左にまとめを開き直す:

- 会話を立て直した (`claude -c` など) ときに、控え (消えていれば、開いたときに返答に書いた 1 行) の `terminal` か置き場所が、今の
  `HC_TERMINAL_ID` か scratchpad と違う (違うままだと、問いの答えがこの会話に届かない)
- 会話の途中で scratchpad が使えなくなった・替わった
- panel に「見張れない」「ファイルが無い」と出たまま

同じ scratchpad で「前の形」と言われただけなら、`pjp hub panel open` を打ち直すだけでよい。

1. 前の控えから、古い問い (`questions`) とまとめ (`summary`) のペインの ID を先に書き留める。その後で
   `pjp hub panel questions --scratchpad '<今の scratchpad>' --close` を打つ (控えの知らない、ユーザーが開いた問いのペインを閉じる。この
   端末へ向いたものだけなので、前の端末を向いた古い問いのペインは 4. で閉じる)
2. 新しい scratchpad に正本を書く。前の正本が残っていれば、前の印 (`pjp hub panel marks --scratchpad '<前の scratchpad>'`) を先に片付ける:
   `pending` を `panel-steps.md` の「段を押した印 (panel.steps.json)」のとおり処理し、`dismissed` の id の節と、Q&A・メモの項目を外してから
   写す (印のファイルは写さないので、ここで拾わない印は消える)。消えていれば今の状況から書く。`fig\` も写す
3. 控えを新しい置き場所に書く: `file`・`source`・`terminal` (`$env:HC_TERMINAL_ID`)・`terminalPane` (`herdr-app ls` で引く、今の端末のペイン)、
   `summary` と `questions` は `null`、`closing` に 1. の ID を閉じる順 (問い、まとめ) に並べる
4. `closing` の先頭から下の「panel のペインを閉じる」で閉じ、閉じるたびに `closing` から外す。問いを閉じ終えるまで、まとめを閉じない
   (閉じられない問いと、控えが消えて ID の分からない前の問いは、画面に残っていればユーザーに閉じてもらってから進む)
5. `closing` を消し、`pjp hub panel open --scratchpad '<今の scratchpad>'` で開く (「別の panel.json で開いている」と出たら、4. が
   残っている)
6. 答えていない問いがあれば `pjp hub panel questions … --open`

会話が要約されて途中が分からなくなったら、控えの `closing` を見て 4. から続ける。新しい panel は、選んだ答えと、置き場所を移したときの
開け閉めを持ち越さない。

### panel のペインを閉じる

閉じるのは、控えた ID を渡す形だけ: `(herdr-app do pane.close --pane <ID> | Out-String).Trim()`。**ID なしで打たない** (今キーボードの
あるペインを閉じる。それがハブの端末なら、会話ごと終わる)。先に次を確かめ、外れたら閉じずにわけを確かめる:

- 控えが読め、ID が空でなく、控えの `summary` (今のまとめ) と違う
- `herdr-app ls | Out-String` が空でなく (空なら読めていない)、ID がそこに出ない (出るのは端末のペイン。panel のペインは出ない)

結果が `{ "ok": true }` か、`no pane` の error (もう閉じている) なら、控えを書き換えて進む。ほかの error なら書き換えずに止まる。

## 「読めない」と出たら

panel の頭に `読めない: SyntaxError … (line L column C)` と出たら、文字列の中に生の改行などがある。push は誤りのある正本を出さないので、
正本を直に読む前の形のペインか、写しを手で書き換えたときにだけ起きる。

1. panel.json を Read で開き、L 行目と前の行を見る。文字列が途中で切れて次の行に続いていれば、Edit で 1 行に継ぎ、間を `\n` の 2 字に
   する。どこか分からなければ、今の状況で全体を Write で書き直す
2. push が通ったら、panel の「読めない」が消えたかを shot で見る (`panel-figures.md` の「見た目を確かめる」)

## 道具が古いとき

「知らない panel の command」と出る・`pjp hub panel marks` の答えに `pending` の欄が無いのは、この skill の新しい道具がまだ届いていないとき
(merge の直後の数分か、配る手順の ⚠)。ユーザーに `dotfiles apply` (Linux は `~/dotfiles/setup --update`) を打ってもらう。届くまでは、ユーザーの
問いには返答の文で答え、木と「いま」だけを Write / Edit で直して push する。書く前に、`marks` の `dismissed` の id の節を消し、`pressed` の `sent` が
true でない印を木の段の `label`・`answer` と照らして拾う。

## ユーザーに panel の動きを聞かれたら

- 開け閉めのボタン: 題の行と一番上の帯に `Expand [all] [1 level]`・`Collapse [all] [1 level]`。`all` はその下を全部、`1 level` は直下
  だけを開け閉めする。ユーザーへの文では `Expand all` のように全部の字で書く
- 🔔: 閉じている間に中身が変わったトグル (開くと消える)。×: 次にハブが書き直したときに消える印 (「戻す」で外せる)
- 問いのペイン: 「全部推奨」は推奨をまとめて選ぶだけで、送るのは「送信」。「入力欄に入れる」は貼るだけで Enter を押さない (このときだけ、
  クリップボードを答えの文で上書きし、ハブの端末へ画面が移る)。「送信」はクリップボードを使わず、画面も動かさない。まとめの上の
  「問い N 件」の「開く」で、ユーザーも問いのペインを開ける
- まとめのペインの段の箱: 単一 answer の段は「入力欄に入れる」「送る」「やめる」、選択肢の段は各選択肢ごとの送信ボタンと小さい「入力欄」ボタンの
  組と「やめる」。「入力欄に入れる」・「入力欄」も問いのペインと同じく Enter を押さずにハブの端末へ貼り、貼れたら押した印を外して箱を閉じる
- 図とミニ絵を押すと、大きく見る小窓が開く

## mod を直したいとき

配った写し (`<herdr-app の home>\mods\pjp-hub-panel\`) は直さない。dotfiles の `win/herdr-app/mods/pjp-hub-panel/` を直す子を立てる
(`pjp-hc-child`)。merge の後に pull と `dotfiles apply` (Linux は `~/dotfiles/setup --update`) で届く。

## herdr-app を直に打つとき

- ペインを開け閉めするときは、ユーザーのキーボードの先を動かさない (動いたら `pane.focus` で元のペインへ戻す)
- `herdr-app do <command>` には、`ConvertTo-Json -Compress` で作った JSON を 1 つの引数で渡す (`pane.close` だけは `--pane <ID>`)。
  `pane.swap` には `pane` と `target` の両方を渡す (`pane` を省くとキーボードのあるペインが動く)
- Windows では、出力をいつも pipeline に流す (`| Out-String`・`| ConvertFrom-Json`・`| Out-Null`)。herdr-app.exe は GUI の exe で、
  PowerShell は pipeline に流すときだけ終わりを待つ (流さないと、出力が空で `$LASTEXITCODE` も前の値のまま)。Linux では素で打てば
  終わりまで待ち、JSON は一重引用符で囲んで渡す
- `herdr-app shot` は、窓に今出ている tab しか撮らず、撮る先を省くとハブの中に書く。手は `panel-figures.md` の「見た目を確かめる」
- 手を PowerShell の関数にまとめるなら、関数の中で出した値は全部返り値に混ざるので、要らない出力は `| Out-Null` で捨てる
