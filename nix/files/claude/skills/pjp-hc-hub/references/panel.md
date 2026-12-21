# panel (pjp-hub-panel) でユーザーに見せる

panel は、ハブの端末の横のペインに出す herdr-app の mod `pjp-hub-panel`。ユーザーへの問い (選んで送る)・ユーザーの問いへの答え
(Q&A。問い 1 つを開け閉めできる項目 1 つにする)・進み具合の木 (この会話の
下に、子と、子の進み具合の段と PR を入れ子にして並べる。チケットがあれば行はチケットにし、ID と題は押すと開くリンク。ユーザーの番の段は
押すと、その段の answer をハブの端末へ送れる)・図 (SVG と、その上に重ねる動き)・図に
描けないことの短い説明 (markdown) を出す。ユーザーは要らなくなった節に × で印を付け、次にハブが書き直したときに消せる。mod は
dotfiles の `win/herdr-app/mods/pjp-hub-panel/` にあり、Windows の runner の手順 `herdr-app-mods` が herdr-app の home の
`mods\pjp-hub-panel\` へ配る (dotfiles-private の ADR 068)。Linux は setup の手順 `bootstrap-herdr-app` が、`dotfiles.herdrApp.mods.enable` の
ホストの `~/.config/herdr-app/mods/pjp-hub-panel/` へ配る (dotfiles の `nix/README.md` の「herdr-app (Linux) のキーと mod」)。

ハブの会話が書くのは正本 (`<scratchpad>\hub-panel\panel.json` と、図の `fig\`) だけで、書いたら道具の 1 手で出す (下の「出す (push)」):

```text
pjp hub panel push --scratchpad '<この会話の scratchpad の絶対パス>'
```

道具は正本を確かめ (`pjp hub panel check` と同じ検査。誤りがあれば、どこにも出さずに終了コード 1)、herdr-app の panel の写し
(`<scratchpad>\hub-panel\herdr-app\panel.json`。mod のペインが読む) と、cc-pages の会話のトップ (`/s/<session id>/`。cc-pages があれば。
最後の行が URL) に出す。ユーザーはどちらで見てもよい。出し忘れは、ターンの終わりの hook (`pjp mark hook stop`) が出し直す。

panel は 2 つのペインに分けて出す (ユーザーの指示 2026-11-17。問いと、まとめ・状況の説明を分け、問いは出たときにペインを足し、
答え終わったら消す)。並びは、ふだんはまとめを左・ハブの端末を右の 2 分割にし、問いが出たら端末を割って、その右に問いを置く
(ユーザーの指示 2026-11-18。この指示を、まとめと端末を入れ替える (`pane.swap`) 依頼ともみなす)。問いは初め端末の左に置いたが、
閉じた幅が左隣のまとめへ行って [まとめ 3/4 | 端末 1/4] になったので、ユーザーの案で端末の右に替えた (同じ日)。

```text
ふだん: まとめを左・ハブの端末を右の 1:1
+--------------------+--------------------+
| まとめ (summary)   |                    |  まとめ: 開いたら残す
|  title・節         |  ハブの端末        |
|                    |                    |
+--------------------+--------------------+

問いがあるとき: 端末を割り、その右に問い (幅は 1/2・1/4・1/4)
+--------------------+---------+----------+
| まとめ (summary)   | ハブの  | 問い     |  問い (questions): 問いがあるときだけ開き、
|  title・節         | 端末    |          |  答えたら閉じる (幅は左隣の端末へ戻る)
|                    |         |          |
+--------------------+---------+----------+
```

- 2 つのペインは同じ写し (道具が正本から書く panel.json) を読む。props の `role` で出すものが分かれる: `"summary"` は title・updated・sections だけ、
  `"questions"` は questions だけ (空なら「問いはありません」)。`role` が無いと、今までどおり 1 つのペインに両方を出す
- ペインを開け閉めするのはハブの Claude。ただしユーザーも、まとめのペインの頭の「問い N 件」の「開く」のボタンで問いのペインを開ける
  (questions があり、問いのペインが無いときだけ mod が出す。自動では開かない)。そのためハブは、問いのペインを控えだけで見ず、
  `pjp hub panel questions` で hc の doc から引く (下の「問いを出す」「答えが届いたら」)。問いのペインは、ユーザーが「送信」すると自分で閉じる。閉じたあとキーボードをハブの端末
  (props の `terminal`) へ戻すのは、ユーザーがそのときハブの端末のある tab を見ているときだけ (送る間に別の space・tab へ移った
  ユーザーを引き戻さない)。自分のペインだと確かめられないときは閉じず、「送った (閉じるのはハブ)」と出す
- 開く・入れ替える・閉じるどのときも、ユーザーのキーボードの先 (今打ち込んでいるペイン) を動かさない
- panel.json の形 (問い・節・図の欄と、図に重ねる marks の種類・進み具合の木と一覧の節の行・消す印と段を押した印のファイル・props) の正は、mod の `main.js`
  の頭のコメント (最初の `import` の行より前)。ここには写さない (写すと mod を直したときに食い違う)。会話で初めて panel を書く前に、
  配った写し `<home>\mods\pjp-hub-panel\main.js` の頭を Read で読む。欄の名前・型・要る欄は、道具と mod が同じ決まり (crate
  `pjp-panel-schema` の `panel.schema.json`) で確かめるので、書いたら `pjp hub panel push` で確かめて出す (下の「panel.json を壊さない」)。ペインの並び (どのペインをどこに開くか) と、いつ何を
  書くかの正はこの文書 (`main.js` の頭のコメントにも、dotfiles #255 の版から同じ並びが書いてある)
- panel は mod のある herdr-app のハブ (Windows と、mod を配った Linux) で使う。ここの手は Windows のハブの会話の PowerShell tool で打つ形で
  書き、SKILL.md の「bash でも PowerShell でも同じ字面」の外にする。Windows のハブは pwsh 7.3 以降が要る (`$PSVersionTable.PSVersion` で
  見る。Windows PowerShell 5.1 は外のコマンドに渡す引数の中の `"` を落とすので、5.1 しか無ければ panel を開かず、返答の文だけで進める)。
  Linux のハブは Bash tool で同じことを打つ (pwsh は要らない。下の「Linux のハブで打つ」)。panel が答えを送るのに打つ
  `hc send` (「答えが届いたら」) は mod の中の話で、これとは別
- `herdr-app do` には、`ConvertTo-Json -Compress` で作った JSON を 1 つの引数で渡す (`pane.close` だけは下の「panel のペインを閉じる」の
  形)
- herdr-app の出力か終了コード (`$LASTEXITCODE`) を使う手は、いつも pipeline の次のコマンドへ流して待つ
  (`$r = (herdr-app do pane.split $arg | Out-String).Trim()`・`herdr-app status | ConvertFrom-Json`・`herdr-app shot <png> | Out-Null`)。
  herdr-app.exe は GUI の exe (PE の subsystem が 2) で、PowerShell は GUI の exe を、出力を pipeline に流すときにだけ終わりまで待つ。
  流さない形 (`` (herdr-app …) -join "`n" ``・`$null = herdr-app …`・行に単独で打つ) は待たずに次へ進み、出力は空・`$LASTEXITCODE` は前の
  コマンドの値のままで、herdr-app は後から書こうとして `failed printing to stdout: パイプを閉じています。 (os error 232)` で panic した
  (2026-11-18。herdr-app 0.1.15・pwsh 7。`status`・`ls`・`do pane.split`・`shot` で)
- 手を PowerShell の関数にまとめるときは、関数の中で出した値 (代入しない式・文字列だけの行・呼んだ関数の出力) がみな返り値に
  混ざる。split したペインの ID を返す関数の中で、行を出すログの関数を呼んだら、ID にログの行が混ざって控えが壊れた (2026-11-18)。
  ログを書く関数は何も出さない形 (`Add-Content` で書くだけ) にし、値を返す関数の中の要らない出力は `| Out-Null` で捨てる
  (herdr-app には `$null = …` を使わない。上の「流して待つ」の決まり)
- `<home>` は herdr-app の home。`HERDR_APP_HOME` → `%XDG_CONFIG_HOME%\herdr-app` → `%USERPROFILE%\.config\herdr-app` の順に決まり
  (ふつうは最後の既定)、次の 1 行がそのパスを出す (Linux は `~/.config/herdr-app` が既定で、下の「Linux のハブで打つ」の 1 行)

```powershell
if ($env:HERDR_APP_HOME) { $env:HERDR_APP_HOME } elseif ($env:XDG_CONFIG_HOME) { Join-Path $env:XDG_CONFIG_HOME 'herdr-app' } else { Join-Path $HOME '.config\herdr-app' }
```

### Linux のハブで打つ

Linux のハブ (dotfiles が mod を配った herdr-app。pwsh は要らない) は、この文書の PowerShell の手を Bash tool で同じに打つ。違うのは次だけ:

- 道具の手 (`pjp hub panel open`・`push`・`questions`・`marks`・`check`・`pjp hub hello`) は同じ字面。パスは `/` で書く
  (`<scratchpad>/hub-panel/panel.json`・`fig/`)
- `<home>` は `${HERDR_APP_HOME:-${XDG_CONFIG_HOME:-$HOME/.config}/herdr-app}` (ふつうは `~/.config/herdr-app`)。配った mod の頭は
  `<home>/mods/pjp-hub-panel/main.js`
- `herdr-app` (`ls`・`status`・`do …`) は素で打てば終わりまで待つ (PowerShell の `| Out-String` の決まりは Windows の GUI の exe の話)。JSON は
  `jq` で読み、`herdr-app do` に渡す JSON は一重引用符で囲む (`herdr-app do pane.close --pane '<ID>'` の形は同じ)
- 印のファイル (`pjp hub panel marks` の 1 行の JSON)・Q&A とメモの項目を足す・押した印を読む手は、下の PowerShell の雛形の代わりに `jq` と
  Write / Edit で書く (同じ欄・同じ id)。時刻は `TZ=Asia/Tokyo date +'%m/%d %H:%M'` (`at`)・`TZ=Asia/Tokyo date +%m%d-%H%M` (`id`)
- メモの項目の `path` は `/` で始まる絶対パスで書く (このマシンの形のパスだけが「開く」「フォルダ」のボタンになる。Windows のパスは
  コピーだけ)。開くのは mod が `xdg-open` (無ければ `open`) で打つ

### 当てる順と、古い mod のとき

- この手順は、`role` を見る mod を Windows に当ててから使う。古い mod は `role` を見ないので、
  2 つのペインに同じもの (問いと節の両方) が出る
- `main.js` の頭のコメントの props に `role` が無ければ古い mod。そのときは問いのペインを開かず (下の「問いを出す」の 2. を
  飛ばす)、まとめのペインに問いも出す。新しい問いを出すときは version を替える (前の答えの「送った: …」の行と選んだ答えを消す
  ため。`role` を見ない mod は開け閉めの覚えも持たないので、替えると畳んだ節も初めの状態に戻る)
- 一覧の節・消す印 (×)・markdown のリンクは dotfiles #256、図の幅合わせと小窓・答えの改行は #255 の mod から (どちらも
  2026-11-19 に Windows に当てた)。`main.js` の頭のコメントに「節を消す印」が無ければ #256 の前の mod で、一覧の節は「知らない節」と
  出て、× は出ない。そのときは一覧の節を置かず、PR とチケットは markdown の節に書く。「大きく見る小窓」も無ければ #255 の前で、
  複数の答えは ` / ` でつないだ 1 行で届く
- 答えを `hc send` で送る形 (「答えが届いたら」) は dotfiles #331 の mod から。`main.js` の頭のコメントの「答えの送り方」に
  `hc send` の字が無ければ #331 の前の mod で、「送信」も段の「送る」もクリップボードを経てハブの端末にフォーカスを移して貼る
  (ユーザーのクリップボードを答えで上書きし、別の space にいるユーザーを端末へ引き戻す)
- 進み具合の木の節 (`work`) は、それを足した後の mod から。配った `main.js` の頭のコメント (最初の `import` の行より
  前) に `type: "work"` の字が無ければ `work` を知らない mod で、`work` の節は「知らない節」と出る。そのときは `work` の節を置かず、
  前の 3 つの節 (子の進み具合 `flow`・PR の一覧 `prs`・チケットの一覧 `tickets`) で書く (「チケット・進み具合・PR」の「`work` を
  知らない mod のとき (3 つの節)」)。version は替えない。見分けるのは次の 1 行 (`work: True` なら `work` を使える。`<home>` は上の
  1 行で出したパス)。会話で初めて panel を書く前に打ち、`work` を知らない mod の間は panel.json を書くたびに (消す印を読むのと同じ
  時に) 打ち直して、True と出たら同じ節の「`work` を知る mod に切り替わったら」のとおり、その書き込みで切り替える
- ミニ絵 (箇条書きの項目の下の小さな図。下の「ミニ絵」) も `work` と同じ直しの mod から。頭のコメントに `ミニ絵:` の字が無ければ (次の 1 行の
  `ミニ絵: False`)、ミニ絵を出せない mod で、markdown の節に絵の行を書かない。False の間は、`work` と同じく panel.json を書くたびに
  打ち直す

- Q&A の節 (`qa`。下の「Q&A (ユーザーの問いへの答え)」) は、それを足した後の mod から。頭のコメントに
  `// Q&A (type "qa"):` の字が無ければ (次の 1 行の `qa: False`)、qa を知らない mod で、qa の節は「知らない節」と出る。そのときは
  同じ節の「qa を知らない mod のとき」のとおり、問いごとの markdown の節で書く。False の間は、`work` と同じく panel.json を書くたびに
  打ち直す

- 段の answer (ユーザーの番の段を押して送る。「チケット・進み具合・PR」の「段の answer (押して送る)」) は、それを足した後の
  mod から。頭のコメントに `// 段の answer:` の字が無ければ (次の 1 行の `段の answer: False`)、answer を知らない mod で、段は押せず、段を
  押した印のファイル (panel.steps.json) も書かれない。それでも answer は書いてよい (この mod は段の label と state だけを読み、ほかの欄を
  捨てる。押せないだけで害は無く、mod を当てれば書き直さなくても押せるようになる)。False の間は、返答の文で段を押してとは頼まず、端末で
  言ってもらう。`work` と同じく panel.json を書くたびに打ち直す

- merge の段 (answer の無い active の段 `merge` を、mod が下の open の PR から answer を作って押せる札にする。「段の answer (押して送る)」の
  「merge の段」) は、それを足した後の mod から。頭のコメントに `// merge の段:` の字が無ければ (次の 1 行の `merge の段: False`)、answer の
  無い merge の段は押せない。False の間は、merge してよいかを今までどおり問いのペインで聞き (「問いを出す」)、`段の answer` と同じく
  panel.json を書くたびに打ち直す

- 段の選択肢 (段の `choices` を、押すと選択肢のボタンが並ぶ札にする。「段の answer (押して送る)」の「段の選択肢 (選んで送る)」) は、それを
  足した後の mod から。頭のコメントに `// 段の選択肢:` の字が無ければ (次の 1 行の `段の選択肢: False`)、mod は `choices` を捨て、その段は
  押せない。False の間は `choices` を書かず、今までどおり 1 つの answer を書く (dotfiles を当てる段なら `<名札> dotfiles の反映 -> 当てた`。
  apply-all・apply-single はユーザーが端末で打つ)。`段の answer` と同じく panel.json を書くたびに打ち直し、True になった書き込みで `choices` に
  替える

- 済んだものを小さく畳んで出す形 (下の「済んだものを残す (小さく畳む)」) は、それを足した後の mod から。頭のコメントに
  `// 済んだもの:` の字が無ければ (次の 1 行の `済んだもの: False`)、古い mod で、`done` の欄が効かず、済んだ行・段・節も小さくならない。
  済んだ節は `collapsed` だけで畳むので、初めて読んだときと version の替わり目にしか畳まれず、後から足した節は開いて出る。それでも
  `done: true` と `collapsed: true` は書いてよい (古い mod は知らない欄を捨てる)。False の間は、`work` と同じく panel.json を書くたびに打ち直す

- 開け閉めの覚え (閉じたトグルを閉じたままにし、閉じたまま中身が変わったトグルに更新の印を出す。開け閉めのボタン。下の「開け閉めの覚えと
  🔔」) は、dotfiles #354 の mod から。頭のコメントに `// 開け閉めの覚え:` の字が無ければ (次の 1 行の
  `開け閉めの覚え: False`)、前の mod で、開け閉めはペインの中にだけあり、version を替える・ペインを開き直すと初めの形に戻る。ハブが
  `collapsed`・`done` を外すと手で開け閉めしていない節が開き、Q&A の項目の `open` を書き換えても開く。id の無い節は位置で覚えるので、前に
  節を足すとずれる。更新の印も開け閉めのボタンも出ない。書き方は変えなくてよい (この文書の手は、どちらの mod でも同じに書く)。False の間は、
  閉じた節を開かないよう、`collapsed` と `done` を外さず、version を替えない (どれも今の決まりのまま)

- いつも出ている英語の開け閉めのボタン (`Expand [all] [1 level]`・`Collapse [all] [1 level]`) と更新の印 🔔 は、dotfiles #356 の mod と、
  その後のいつも束ねる直し (dotfiles #357) から。#356 だけの mod は、4 つを全部の字 (`Expand all` など) で並べ、狭いペインの
  トグルの行でだけ束ねる (押して効くことは同じ。見分けの字は無い)。
  `開け閉めの覚え: True` でも、頭のコメントに `Expand all` の字が無ければ (次の 1 行の `英語のボタン: False`)、#354 の mod で、更新の印は 🆕、
  開け閉めのボタンは上下の山のアイコン 1 つで、押すと帯「入れ子ごと ▾ 開く ▸ 閉じる」「直下だけ ▾ 開く ▸ 閉じる」(上の帯は「直下だけ」の
  代わりに「節だけ」) が出る。開け閉めの覚えは同じで、ハブの書き方も変わらない。ユーザーにボタンや印の意味を答えるときだけ、この形で答える

- まとめのペインの「問いを開く」ボタン (questions があり、同じ tab に問いのペインが無いときに「問い N 件」と「開く」を出す。mod の
  `main.js` の頭のコメントの「問いを開くボタン」) は、それを足した後の mod から。頭のコメントに `// 問いを開くボタン:` の字が無ければ
  (次の 1 行の `問いを開くボタン: False`)、ユーザーは問いのペインを自分では開けない。ハブの手は変わらない (どちらの mod でも、問いのペインは
  `pjp hub panel questions` で doc から引く)。False の間は、ユーザーから問いが見えないと言われたら `--open` で開く

- 全行トグル (`work` の `ticket`・`pr`・`item` すべてで `steps`・`children`・`note` を持つ行、`flow` の `steps` を持つ行、`tickets`・`prs` の `note` を持つ行をトグル可能にし、済んだ行を既定で 1 行に小さく畳む) は、頭のコメントに `steps・children・note のどれかを持つ行` の字がある mod から (次の 1 行の `全行トグル: True`)。False の間は `work` の `steps` か `children` を持つ `ticket` 行だけがトグル対象で、`item`・`pr`・`note` のみ行や `flow`・`tickets`・`prs` の行にはトグルが出ない (ハブの書き方は変わらない)

- marks の period の読み方 (pulse・dot の period を 100〜86400000 ms に収め、数でない・0 以下なら既定にする。flow の speed・color・label の
  text も herdr-app が投げない値にする。`main.js` の頭のコメントの「marks の period」) は、それを足した後の mod から。頭のコメントに
  `// marks の period:` の字が無ければ (次の 1 行の `marks の period: False`)、古い mod で、次のどれかの mark が 1 つでもあると、panel 全体を
  描き直せなくなる (「This view could not be re-rendered」と出て、前に描けた版のまま): 100 ms より短い・24 時間より長い・数でない period
  (秒のつもりの `1.6` など)・0・数でない・とても遅い flow の speed・字でないか `#` の後が 3・6・8 桁の 16 進でない color (`#e5c07`・`#rgba`
  など)・オブジェクトの label の text・null の mark・配列でない marks・字でない src の image の節。書き方は変わらない (period はいつもミリ秒で
  書く。`panel-figures.md` の「動きの置き方」)。False の間に描き直せなくなったら、その mark を直して書き直す

- 外部タスク (`work` の木の `kind: "task"`・別名 `"issue"`。媒体名札 `source`・拡張ステータス色・`state` フォールバック・`done` boolean 上書き・ID コピー。「チケット・進み具合・PR」の「外部タスク管理アイテム (`kind: "task"`)」) は、頭のコメントに `// 外部タスク (kind "task"):` の字がある mod から (次の 1 行の `外部タスク: True`)。`外部タスク: False` の古い mod では `"task"` / `"issue"` が `item` として扱われ、`source` や状態チップ・ID コピーが出ない。False の間は `kind: "item"` (または状態が Dev Tracker 語彙に合うなら `ticket` 行) にして、`source` や状態を `title` か `note` に添える

- 会話メモの節 (`type: "memo"`。下の「メモ (会話中のふとした情報)」) は、頭のコメントに `// メモ (type "memo"):` の字がある mod から (次の 1 行の `memo: True`)。`memo: False` の古い mod では `memo` の節は「知らない節」と出る。False の間は同じ節の「`memo` を知らない mod のとき」のとおり、`work` のすぐ下に `markdown` 節で書く。True になったら次の書き込みから `type: "memo"` に切り替える

- 欄の検査 (panel.json の欄が決まりと合わないと、panel の頭に `⚠ 誤り|警告 <欄の場所>: <わけ>` を 3 行まで出す。mod の `main.js` の頭の
  コメントの「欄の検査」) は、それを足した後の mod から。頭のコメントに `// 欄の検査:` の字が無ければ (次の 1 行の `欄の検査: False`)、
  mod は知らない欄を黙って捨て、ユーザーにも見えない。ハブの手は変わらない (どちらの mod でも、書くたびに `pjp hub panel push` で確かめて出す。
  道具と mod はどちらも Windows の runner が配るので、ふつうは揃う)

- 問いのペインの「全部推奨」(答えの欄のボタンの組の頭。推奨のある問いごとに推奨を選び、送りはしない。mod の `main.js` の頭のコメントの
  「全部推奨」) は、それを足した後の mod から。頭のコメントに `// 全部推奨:` の字が無ければ (次の 1 行の `全部推奨: False`)、ユーザーは推奨を
  問いごとに押して選ぶ。ハブの書き方は変わらない (どちらの mod でも `recommended` を付ける)。ユーザーにボタンの有る無しを答えるときだけ見る

- インラインコードの回避 (markdown の文と図の説明のインラインコードのうち、中身が約物と空白か空白で始まるものを、mod が囲みを分けて
  TextView に渡す。`main.js` の頭のコメントの「インラインコードの回避」) は、それを足した後の mod から。頭のコメントに
  `// インラインコードの回避:` の字が無ければ (次の 1 行の `インラインコードの回避: False`)、古い mod で、日本語の文の中の
  `` `! gh auth refresh -h github.com` `` のように、中身が約物 (`.` `,` `;` `:` `!` `?` `)` `]` `}` `”` `’`) と空白か、空白で始まる
  インラインコードの行が、その囲みの頭で折り返すと、herdr-app 0.1.20 が panic して窓ごと落ちる (起動のたびに同じ panel.json を読んで
  落ち続ける)。False の間は、そうしたインラインコードを書かない: 頭の約物を別の囲みに分ける (`` `!` `gh auth refresh -h github.com` ``) か、
  「」で囲む。True なら書き方は変わらない

```powershell
$h = ((Get-Content -Raw '<home>\mods\pjp-hub-panel\main.js') -split '(?m)^import ', 2)[0]; "work: $($h.Contains('type: "work"'))  ミニ絵: $($h.Contains('ミニ絵:'))  qa: $($h.Contains('// Q&A (type "qa"):'))  段の answer: $($h.Contains('// 段の answer:'))  merge の段: $($h.Contains('// merge の段:'))  段の選択肢: $($h.Contains('// 段の選択肢:'))  済んだもの: $($h.Contains('// 済んだもの:'))  開け閉めの覚え: $($h.Contains('// 開け閉めの覚え:'))  英語のボタン: $($h.Contains('Expand all'))  全行トグル: $($h.Contains('steps・children・note のどれかを持つ行'))  問いを開くボタン: $($h.Contains('// 問いを開くボタン:'))  marks の period: $($h.Contains('// marks の period:'))  外部タスク: $($h.Contains('// 外部タスク (kind "task"):'))  memo: $($h.Contains('// メモ (type "memo"):'))  全部推奨: $($h.Contains('// 全部推奨:'))  インラインコードの回避: $($h.Contains('// インラインコードの回避:'))  欄の検査: $($h.Contains('// 欄の検査:'))"
```

## panel.json を壊さない (書き換えるたびに読む)

panel (JS の `JSON.parse`) は、JSON の文字列の中の生の改行・タブなどの制御文字、末尾のカンマ、コメント、一重引用符を読めない。読めない
panel.json を書くと、panel の頭に `読めない: SyntaxError: Bad control character in string literal in JSON at position … (line L column C)`
のように出て、まとめも問いも出なくなる。ハブからは見えず、ユーザーが見つけるまで気づけない (2026-12-02〜03 に、「いま」の markdown の
text を sed と PowerShell の script の regex の置換で書き換え、文字列に生の改行が入った。確かめに使った `ConvertFrom-Json` は通った。
前にも同じことが起きた)。

JSON として読めても、mod の知らない欄で書いた項目は中身が空に出る (mod は知らない欄を黙って捨てる。メモの項目の中身を `label`・`value`・
`detail` でなく `text` に書き、札だけが並んだ)。要る欄が無い・型が違う・知らない type の節も、その節や項目が出ない。

- **書き換えたら、どの手でも、その都度 `pjp hub panel push --scratchpad '<この会話の scratchpad の絶対パス>'` で確かめて出す** (Write・
  Edit・sed・PowerShell や bash の script・`ConvertTo-Json` のどれでも。1 つの往復で何度書いても、書くたびに)。JSON として読めるか
  (`JSON.parse` と同じく生の制御文字・末尾のカンマ・コメント・一重引用符を落とす) と、欄の決まり (mod が読む欄の名前・型・要る欄) を
  見て、1 行ずつ `誤り|警告 <欄の場所>: <わけ>` を出す (場所は `sections[<節の id>].items[<項目の id>].<欄>`)。誤りがあれば、写しにも
  cc-pages にも出さずに終了コード 1 (panel には前の版が残る)、警告だけなら出して 0。出さずに確かめるだけなら
  `pjp hub panel check '<panel.json の絶対パス>'` (同じ行を出す)
  - 誤り (要る欄が無い・型が違う・知らない type の節) も警告 (決まりに無い欄) も、次の書き込みや返答の前に直す。警告で終了コードが 0 なのは、
    mod が後で欄を足したときに古い道具で止まらないためで、直さなくてよいわけではない
  - 欄の意味は mod の `main.js` の頭のコメント。欄の名前・型・要る欄の正は dotfiles の `nix/pkgs/pjp-tools/crates/pjp-panel-schema/panel.schema.json`
    (mod の panel の頭の ⚠ の行と、Stop の hook も同じ決まりで同じ行を出す)
  - 道具が古く `pjp hub panel push` が無い (`pjp hub --help` に `panel push` の字が無い) ときは、mod のペインが正本を直に読む前の形
    なので、出さずに `pjp hub panel check` で確かめる (それも無ければ `System.Text.Json` で読む。下の雛形がどれも打つ)
- 確かめ忘れても、雛形の Stop の hook (`pjp mark hook stop`) がターンの終わりに同じ検査をし、まだ知らせていない行があれば 1 回だけ
  ターンを続けさせる (同じ行では続けさせない)。知らされたら直して `pjp hub panel push` で出す (誤りのある正本は hook も出さない)
- **`ConvertFrom-Json` の「読めた」を確かめにしない。** 生の改行・タブなどの制御文字、末尾のカンマ、コメント、一重引用符を通す
  (生の改行の入った文字列を `ConvertFrom-Json` は読み、`System.Text.Json` と `JSON.parse` は落とした。2026-12-03 に pwsh 7.6 と
  node 24 で確かめた)。`herdr-app status` の errors にも panel の中の「読めない」は出ない
- **panel.json の文字列を sed や regex の置換 (`-replace`・`[regex]::Replace`) で書き換えない。** 直す手は次の 3 つだけ:
  - 全体を Write で書き直す
  - Edit で直す (`old_string` / `new_string`。markdown の改行は `\n` の 2 字で書く)
  - `ConvertFrom-Json` で読んで直したオブジェクトを `ConvertTo-Json -Depth 20` で書く (下の雛形)。オブジェクトの字に入れた改行
    (`` "`n" ``) は、`ConvertTo-Json` が `\n` に直して書く
- 置換で入る罠 (どれも生の改行が JSON の文字列に入る):
  - GNU sed は、置換の右側の `\n` を改行に替える (`sed 's/x/x\ny/'` は x の後ろで行を割る)
  - PowerShell の一重引用符の文字列は、中の改行をそのまま持つ (行をまたいで書いた・sed の出力を写した)。二重引用符の `` `n `` も改行
  - bash の `$'…\n…'`・`echo -e`・`printf` の `\n` も改行

```powershell
# 書く手の雛形。書く前に System.Text.Json で読み、読めなければ書かずに止まる。書いたら確かめて出す
# 埋めるもの: <この会話の scratchpad の絶対パス>。$panel は書く中身 (今の panel.json を ConvertFrom-Json で読んで直したもの)
$sp = '<この会話の scratchpad の絶対パス>'
$file = Join-Path $sp 'hub-panel\panel.json'
$json = $panel | ConvertTo-Json -Depth 20
try { [System.Text.Json.JsonDocument]::Parse($json).Dispose() }
catch { throw "書かない (JSON として読めない): $($_.Exception.Message)" }
Set-Content -LiteralPath $file -Value $json -Encoding utf8NoBOM
# 書いた後に確かめて出す (下の塊と同じ。誤りなら例外、警告は行を見て直す)
$help = pjp hub --help | Out-String
if ($help.Contains('pjp hub panel push')) { pjp hub panel push --scratchpad $sp | Out-String; if ($LASTEXITCODE -ne 0) { throw "panel.json の欄に誤りか、出せない所がある (上の行を直す)" } }
elseif ($help.Contains('pjp hub panel check')) { pjp hub panel check $file | Out-String; if ($LASTEXITCODE -ne 0) { throw "panel.json の欄に誤り (上の行を直す)" } }
else { [System.Text.Json.JsonDocument]::Parse((Get-Content -Raw -LiteralPath $file)).Dispose(); 'json ok (System.Text.Json。道具が古く、欄は確かめていない)' }
```

```powershell
# Write・Edit で書いた後に確かめて出す。pjp hub panel push が誤りと警告を 1 行ずつ出す (誤りなら出さずに例外。警告も直す)。道具が
# 古ければ check か System.Text.Json で読む (読めなければ例外が出る。LineNumber と BytePositionInLine は 0 から数える)
$sp = '<この会話の scratchpad の絶対パス>'
$file = Join-Path $sp 'hub-panel\panel.json'
$help = pjp hub --help | Out-String
if ($help.Contains('pjp hub panel push')) { pjp hub panel push --scratchpad $sp | Out-String; if ($LASTEXITCODE -ne 0) { throw "panel.json の欄に誤りか、出せない所がある (上の行を直す)" } }
elseif ($help.Contains('pjp hub panel check')) { pjp hub panel check $file | Out-String; if ($LASTEXITCODE -ne 0) { throw "panel.json の欄に誤り (上の行を直す)" } }
else { [System.Text.Json.JsonDocument]::Parse((Get-Content -Raw -LiteralPath $file)).Dispose(); 'json ok (System.Text.Json。道具が古く、欄は確かめていない)' }
```

- 「いま」の text だけを直すときも、上の雛形で `$panel` の節を引いて直す
  (``($panel.sections | Where-Object { $_.id -ceq 'now' }).text = "- **見出し**`n  - 詳細"``)。字を置換で継ぎはぎしない

### 「読めない」と出たら

1. panel の頭の `line L column C` の L は 1 から数えた行 (Read の行番号と同じ)、C は 1 から数えた字の位置。panel.json を Read で
   開き、L 行目 (前後も) を見る。生の改行が入ったときは、文字列が L 行目の C 字目の手前で切れ、残りが次の行の頭に続いている
2. 直前に書き換えた所を戻す。切れた 2 行を 1 行に継ぎ、間を `\n` の 2 字にする (Edit で)。どこを壊したか分からなければ、今の状況で
   全体を Write で書き直す
3. 上の確かめ (`pjp hub panel push`。道具が古ければ `check` か `System.Text.Json`) が通るまで直し、通ったら panel の頭の「読めない」が
   消えたかを shot で見る (「見た目を確かめる」)。panel は写しが変われば読み直すので、開き直さなくてよい (panel の頭に「見張れない」が
   出ていれば「開き直す・置き場所を移す」)。新しい形では誤りのある正本は写しにならないので、「読めない」は前の形のペイン
   (正本を直に読む) か、写しを手で書き換えたときだけ出る

## いつ使うか

- 使えるのは mod のあるハブだけ: `<home>\mods\pjp-hub-panel\main.js` がある所 (Windows の runner が配った所と、Linux の setup が配った所)
  で、PATH に herdr-app と、Windows では pwsh (7.3 以降) があり、hc の端末の中の会話 (T3 Code の会話でない)。無ければ panel を使わず、
  返答の文だけで進める
  (`pjp hub panel open` と `pjp hub hello` の panel の行が、同じ決まりで「使わない」と出す)
- 使えるハブでは、会話の一発目 (最初の返答の前) にまとめを開く (下の「開く」。ユーザーの確認 2026-12-09。SKILL.md の「1. 会話の始め」)
- 使う場面:
  - ユーザーに問いを出す (子の PR を merge してよいか・merge の後に release まで行うか・選択肢から選んでもらう)
  - ユーザーの問い (知りたいこと・確かめたいこと) に答える: まとめの一番上の Q&A の節に項目を足して書き、端末には
    「panel の Q&A に答えた: <問いの要旨>」の 1 行だけを返す (下の「Q&A (ユーザーの問いへの答え)」)
  - この会話・子の進み具合・PR・対応する外部タスク管理アイテム (GitHub Issue・Jira・Linear・Backlog 等) を、進み具合の木で見せる (panel を初めて書くときから一番上 (Q&A の節があればその下) に置き、子を立てた・子の報告で
    段が進んだ・PR や外部タスクが出てきたときに行を進める。下の「チケット・進み具合・PR」)
  - 会話中にふと出てきた有用な情報 (ファイルの保存先パス・確認用 URL・コマンド・ID 等) を、進み具合の木のすぐ下の会話メモ節 (`memo`) に 1 単位ずつ記録する (下の「メモ (会話中のふとした情報)」)
  - 状況・流れ・手順・比べる案・ユーザーにしてほしいこと (どこを見て何を押すか) を説明する
- 説明は**まず図 (SVG と marks の動き) で描き**、文は図の上の「いま」・図の下の 1 行 (caption)・図に描けないこと (条件・例外・
  写して打つコマンド) に留める (ユーザーの指示 2026-11-18)。「いま」と図に描けないことの箇条書きは、太字の見出しの項目を親にし、
  詳細をその下に一段下げた子の項目にする (ユーザーの指示 2026-11-19。見出しの項目は「いま」が 1〜3 つ・図に描けないことが 3〜5 つ、
  詳細はそれぞれ 1〜3 行)。文だけで足りるのは 1〜3 行の知らせなどに限る。何を図にするか・1 枚の形・色・動き・箇条書きの形・
  雛形 (`@SKILL_DIR@/assets/panel/`) は `panel-figures.md` (panel に説明を書く前に読む)
- panel のペインが無ければ開く (下の「開く」。開き忘れた会話には hook が開くコマンドを差し込む。「開いていない会話の hook」)。ペインを作る・閉じるのはユーザーの画面を変える操作だが、ユーザーの指示 (2026-11-17。
  問いだけでなく、今の状況の解説と図 (動く図も) を出せる panel にして状況を分かりやすくする指示と、上の 2 つのペインに分ける指示) を、ハブの会話で panel のペインを開け閉めする依頼とみなす
- panel は返答の補い。問いは返答の文にも短く書く (ユーザーが panel を見ていないことがある)。ユーザーの問いへの答えだけは
  逆で、答えの本文を panel の Q&A に書き、端末には 1 行だけ返す (ユーザーの指示 2026-11-23。端末では子の返答と重なって、どこで
  答えたか分からなくなるため)

## 置き場所

| もの | 置き場所 | わけ |
| --- | --- | --- |
| 正本 (panel.json) | scratchpad の panel のフォルダ (`<scratchpad>\hub-panel\panel.json`。`pjp hub panel open` が初めの中身を置く)。ハブの会話だけが書く | 道具が読んで出す元。label `pjp.panel` の先 (hook が木の漏れと欄を比べ、出し忘れを出し直す)。ハブの中・repo の中には置かない (ハブの決まり) |
| herdr-app の panel の写し | `<scratchpad>\hub-panel\herdr-app\panel.json`。道具 (`pjp hub panel push`・hook) だけが書き、mod のペインが読む (props の file)。ハブは読みも書きもしない | mod は写しのフォルダを見張って読み直す。図を herdr-app の home へ写したパスに書き換えてある。誤りのある正本は写しにしないので、panel には前の版が残る |
| ペインの控え (panes.json) | panel のフォルダの隣 (`<scratchpad>\hub-panel-panes.json`。同じ道具が書く) | panel のペインの ID は `herdr-app ls` に出ず、開いたときの結果か hc の doc herdr-app からしか引けない。会話が要約されても引けるようファイルに控える。panel のペインを開くときに割る端末のペインの ID も控える。panel のフォルダに置くと、書くたびに panel が読み直す |
| 図 (SVG) | 正本の隣の `fig\` (`<scratchpad>\hub-panel\fig\<名前>.svg`)。src と絵の行には `fig/<名前>.svg` と書く。ミニ絵は名前を `mini-<名前>.svg` にする (「ミニ絵」) | 道具が herdr-app の home の `pjp-hub-panel-media\push\<正本の鍵>\<中身の指紋>-<名前>.svg` へ写して写しの src を書き換え (panel の `image()` は herdr-app の home の下しか読めない)、cc-pages には正本のフォルダから写させる。名前を中身から作るので、同じ名前で描き直してよい |
| 消す印 (panel.dismiss.json) | 写しの隣 (`hub-panel\herdr-app\`)。panel が書き、ハブは `pjp hub panel marks` で読むだけ (「節を消す印 (×)」) | panel が props の file (写し) の名前から決める |
| 段を押した印 (panel.steps.json) | 写しの隣。panel が書き、ハブは `pjp hub panel marks` で読むだけ (「段を押した印 (panel.steps.json)」) | 消す印と同じ |
| 開け閉めの控え (panel.view.json) | 写しの隣。panel だけが書き、ハブは読みも書きもしない (「開け閉めの覚えと 🔔」) | 消す印と同じ。トグルごとの開け閉めと、閉じたときに見た中身を控え、ペインを開き直しても残す |
| `pjp hub bake` の写し (marks を焼いた SVG。panel の外で図を動かして見せるとき) | scratchpad の、panel のフォルダの外 (例 `<scratchpad>\baked\`)。`pjp hub bake` の `--out` に渡す (「図」) | panel のフォルダの中に書くと、`fig\` の図を同じ名前で上書きしうる。herdr-app の home の中は、図のフォルダや mod のフォルダを書き換える (`pjp hub bake` はどちらも断る) |

- panel のフォルダ (`hub-panel\`) には、正本と `fig\` のほか (控え・shot・子への答え・下書き) を置かない。`herdr-app\` は道具と panel が書く
- どれも Write で絶対パスに書ける (無いフォルダは Write が作る。git の外なので、hook の `pjp hub guard` は止めない)
- 図を herdr-app の home (図のフォルダ・mod のフォルダ) に置かない。道具が写す (mod のフォルダは dotfiles が配るフォルダで、ファイルを
  保存すると mod ごと読み直す)
- 前の形 (道具が写しを書く前の形) の会話は、mod が正本を直に読み、図を `<home>\pjp-hub-panel-media\<会話の名前>\` に置いて src を
  `<会話の名前>/<名前>.svg` と書いた。その形の図とパスは今も読める (道具は写しで書き換えず、cc-pages には home の中の絶対パスで渡す)。
  新しく描く図は `fig\` に置く (前の形のペインには `fig\` の図が出ないので、`pjp hub panel open` を打ち直して写しのペインに移す)
- 控えの形 (`questions` は問いのペインが無ければ `null`)。`questions` は、まとめのペインの「開く」でユーザーが開いた問いのペインを知らない
  ので、使う前に `pjp hub panel questions --scratchpad '<…>'` で hc の doc に合わせる (道具が控えを書き直す。下の「問いを出す」)。`terminalPane` はこの会話の端末が入っているペインの ID (「開く」の 2. で
  引く)。まとめも問いも、このペインを割って開く。`closing` は開き直す間だけ置く、これから閉じる古い panel のペインの ID (「開き直す・
  置き場所を移す」)。ペインを開けた・閉じたら、その場で Write で書き直す。ID は覚えに頼らず、使う前に控えから読む
- `terminalPane` が無い控えは、この並びより前の手順 (まとめを端末の右に開き、問いはまとめの下に開いた) で開いた panel のもの。次に
  問いを出す前に「開き直す・置き場所を移す」で今の並びに開き直す

```json
{ "file": "<写しの絶対パス (props の file)>", "source": "<正本の絶対パス>", "terminal": "<props の terminal>", "terminalPane": "p12", "summary": "p20", "questions": "p21" }
```

`file` が正本 (と `source` が無い) の控えは、前の形で開いた panel のもの。

## panel のペインを開く・閉じる (共通の手)

### 端末を割って開く (split・キーボードの先・まとめは入れ替え)

まとめのペインは、`pjp hub panel open` がこの節の手順 (割る・キーボードを戻す・入れ替える・控え・label) を 1 手で打つ (下の「開く」)。
問いのペインは `pjp hub panel questions --open` が同じ手順 (割る・キーボードを戻す・控え) を 1 手で打つ (下の「問いを出す」)。
この節の script を手で流すのは、道具が `panel`・`panel questions` を知らないとき (古い pjp-tools) だけ。

panel のペインは、まとめも問いも、この会話の端末のペイン (控えの `terminalPane`。初めて開くときは `herdr-app ls` で引く) を `right` に
割って開く。herdr-app 0.1.15 の `pane.split` は元のペインを半分に割り、新しいペインを右か下に置くだけで (左・上は無い)、幅を
決める・そろえる command も無い (`layout.resize` は窓の layout の node だけで、タブのペインには効かない)。まとめは端末の左に置く
ので、割ってから `pane.swap` で新しいペインと端末の場所を入れ替える。問いは割ったまま端末の右に置く。まとめを開くと
[まとめ | 端末] の 1:1 になり、続けて問いを開くと端末の半分が問いになって [まとめ 1/2 | 端末 1/4 | 問い 1/4] になった (2026-11-18。
表示の px で 859・430・428)。

ユーザーが見ている tab で split すると、キーボードは新しいペインへ動いた (2026-11-18。まとめ・問いのどちらも)。そこで split の
前後で `herdr-app status` の space・tab・focused_pane を見て、同じ space・tab のままキーボードが新しいペインへ動いていたら、
`pane.focus` で前のペインへ戻す (まとめは、戻してから入れ替える)。`pane.swap` はペインを動かすだけでキーボードの先を動かさず、
ユーザーが見ている tab では、端末にあったキーボードは入れ替えた後も端末にあった (2026-11-18)。

ユーザーが見ていない tab で split しても、表示の space・tab と `focused_pane` (ユーザーが今いるタブのキーボードの先) は動かな
かった。ただし割ったタブの中のキーボードの先は新しいペインへ移り、ユーザーがそのタブに戻ると、キーボードは端末でなく新しい
ペインにあった (2026-11-18。見ていない間に開き直したまとめで、戻った 3 回とも)。split の前後の status はユーザーの見ている
別のタブを返すので、下の script の「戻す」の条件に当たらない。そこで script (と `pjp hub panel open`) は、割ったのが見ていない tab なら
`見ていない tab で割った` の行を出す。その行が出たら「見ていない tab で開いたとき」の道具を裏で流し、ユーザーが来たときに
端末へ戻す。

```powershell
# 埋めるもの: <端末のペイン>・<summary か questions>・<panel.json の絶対パス>
# <端末のペイン>: 控えの terminalPane (道具の無いときにまとめを開くなら、herdr-app ls で引いたこの端末のペイン)
# まとめ (summary) は割った後に端末と入れ替えて左へ移す。問い (questions) は入れ替えず、端末の右に置く
$t = '<端末のペイン>'
$role = '<summary か questions>'
$me = hc get $env:HC_TERMINAL_ID --json | Out-String | ConvertFrom-Json
$sp = "$($me.labels.'herdr.space')"; $tb = "$($me.labels.'herdr.tab')"   # ハブの端末がいる space と tab
$ls = herdr-app ls | Out-String
if (-not $t -or $ls -notmatch "\b$([regex]::Escape($t))\b") { "端末のペイン [$t] が herdr-app ls に出ない。割らない" }
else {
  $before = herdr-app status | ConvertFrom-Json
  $arg = @{ direction = 'right'; pane = $t; mod = 'pjp-hub-panel'
            props = @{ file = '<panel.json の絶対パス>'; terminal = $env:HC_TERMINAL_ID; role = $role } } | ConvertTo-Json -Compress
  $r = (herdr-app do pane.split $arg | Out-String).Trim()
  $code = $LASTEXITCODE
  $after = herdr-app status | ConvertFrom-Json
  "split: $code $r"
  "errors: $(ConvertTo-Json -Compress -InputObject $after.errors)"
  if (-not $before -or -not $after) { 'herdr-app status が読めない (キーボードの先を確かめられない)' }
  $new = if ($code -eq 0) { ($r | ConvertFrom-Json).pane }
  if (-not $sp -or -not $tb) { 'ハブの端末の space・tab を引けない (hc get の labels)。見ていない tab で割ったかを確かめられない' }
  elseif ($new -and $before -and -not ("$($before.space)".EndsWith($sp) -and "$($before.tab)".EndsWith($tb))) {
    "見ていない tab で割った ($new)。ユーザーが来たとき、キーボードは panel のペインに残る"
  }
  if ($new -and $before.focused_pane -and $before.focused_pane -ne $new -and $after.focused_pane -eq $new -and
      $after.space -eq $before.space -and $after.tab -eq $before.tab) {
    $o = (herdr-app do pane.focus (@{ pane = $before.focused_pane } | ConvertTo-Json -Compress) | Out-String).Trim()
    "キーボードを $($before.focused_pane) へ戻した: $LASTEXITCODE $o"
  }
  if ($new -and $role -eq 'summary') {
    $o = (herdr-app do pane.swap (@{ pane = $new; target = $t } | ConvertTo-Json -Compress) | Out-String).Trim()
    "swap: $LASTEXITCODE $o"
    # hook が panel の木の漏れを比べる先 (「チケット・進み具合・PR」の「木の漏れの hook」)
    $o = (pjp mark panel '<panel.json の絶対パス>' 2>&1 | Out-String).Trim()
    "panel の印: $LASTEXITCODE $o"
  }
  $s = herdr-app status | ConvertFrom-Json
  if ($new -and $before -and ($s.space -ne $before.space -or $s.tab -ne $before.tab -or $s.focused_pane -ne $before.focused_pane)) {
    "!! 画面かキーボードの先が split の前と違う (space=$($s.space) tab=$($s.tab) focused=$($s.focused_pane))"
  }
}
```

- `割らない` で止まったら、`terminalPane` が古い (端末のペインでない) か空。`herdr-app ls` (spaces > tabs > terminals の JSON。
  端末ごとに `terminal` と `pane` が出る。panel などの mod のペインは出ない) で今の端末のペインを引き直し、控えを直してから打つ。今の端末のペインかどうか (別の端末のペインでないか) は、会話を立て直したときの props の
  確かめ (「開き直す・置き場所を移す」) で見る
- split の結果は `{"pane": "<作ったペインの ID>"}` (失敗なら `{ "error": "…" }` と終了コード 1)。出た ID をすぐ控え (panes.json)
  に書く。swap の結果は `{ "ok": true }` だった
- `errors` が空かを見てから、shot で panel が出ているかを見る (下の「見た目を確かめる」)。panel の中の誤り (「読めない」「ファイルが無い」
  「見張れない」) は panel の頭に出るだけで、`herdr-app status` には出ない。「読めない」は上の「panel.json を壊さない」の「「読めない」と
  出たら」
- `pane.focus` も JSON の 1 引数で渡す (`{"pane": …}` か `{"terminal": …}`)。この形で、split で新しいペインへ動いたキーボードを
  ハブの端末へ戻せた (2026-11-18)。`戻した:` の終了コードが 0 でなく、前のペインがハブの端末なら、
  `(herdr-app do pane.focus (@{ terminal = $env:HC_TERMINAL_ID } | ConvertTo-Json -Compress) | Out-String).Trim()` で 1 度だけ
  打ち直してよい。どちらにしても `pane.close` で代わりにしない (前のペインはふつうハブの端末で、閉じると会話が終わる)
- `pane.swap` には `pane` と `target` の両方を渡す。`pane` を省く (null も同じ) と、キーボードのあるペイン (ふつうはハブの端末) が
  入れ替わる。script は split が ID を返したときだけ入れ替える
- `!!` の行が出たら、開いた後のユーザーの画面かキーボードの先が、split の前と違う。同じ space・tab のままキーボードだけが動いて
  いれば、`pane.focus` で前のペインへ戻す。space か tab が替わっていたら何も打たず (ユーザーの画面を替える command は打たない)、
  返答に 1 行書く
- 入れ替えるのは、まとめを開くときに割ったばかりの 2 つ (新しいまとめと端末) だけにする。同じ幅なので、swap の後に幅が場所に
  付いてもペインに付いても同じ並びになる (どちらなのかは確かめていない。2026-11-18 に入れ替えた組はどれも同じ幅で、見分けられ
  なかった)。幅の違うペイン (3 列のときのまとめと端末など) は入れ替えない
- `swap:` の終了コードが 0 でなければ、すぐ 1 度だけ打ち直す (割ったばかりで同じ幅のうちなら、入れ替えても幅は崩れない):
  `(herdr-app do pane.swap (@{ pane = '<まとめ>'; target = '<端末のペイン>' } | ConvertTo-Json -Compress) | Out-String).Trim()`。
  それでも入れ替わらなければ、まとめは端末の右に開いたまま (panel は使える)。控えはふだんどおり書き、返答に 1 行添えて進める。
  ユーザーは、ペインの上端の真ん中のつまみをドラッグし、相手のペインの真ん中に落とせば入れ替えられる
- terminal は問いのペインが答えを送る先。まとめのペインには要らないが、古い mod (role を見ない) でも答えが届くように付ける
- `見ていない tab で割った` の行が出たら、控えを書いてから、下の「見ていない tab で開いたとき」の道具を裏で流す
- `panel の印:` は、まとめを開いたときに、この端末に label `pjp.panel` (panel.json の絶対パス) を付けた結果。終了コードが 0 で
  なければ、出た文のとおり直して `pjp mark panel '<panel.json の絶対パス>'` を打ち直す (panel は使える。付かないと、木の漏れの
  hook が働かない)

### 見ていない tab で開いたとき (戻ったときのキーボード)

ユーザーがハブのタブに来るまで裏で待ち、来たときにキーボードが panel のペイン (控えの `summary`・`questions`) にあれば、端末の
ペイン (控えの `terminalPane`) へ戻す。来たタブはユーザーが見ているタブなので、`pane.focus` は上の script で戻すのと同じ手に
なる。見ていないタブのペインに `pane.focus` を打つと、ユーザーの画面がそのタブへ移るかもしれない (試していない) ので、来る前には
打たない。道具の `refocus` を、Bash か PowerShell の tool の run_in_background で流す (終わると知らせが来る):

```text
pjp hub panel refocus --scratchpad '<この会話の scratchpad の絶対パス>'
```

- 0.5 秒ごとに `herdr-app status` を見て、ユーザーがこの会話の端末のある space・tab を見ていたら、控え (`<scratchpad>\hub-panel-panes.json`)
  を読み、キーボードが panel のペインにあれば `ユーザーが来た。キーボードを <panel> から <端末> へ戻した` と出して戻す。panel のペインに
  なければ `… にあった (戻さない)` と出す。ユーザーが別の space を見ている間に開き直したまとめで同じ手を流すと、ユーザーが来たときに
  キーボードは端末に戻り、画面はユーザーが来たときのままだった (2026-11-18。PowerShell の script で)
- ユーザーが来た最初の 1 回だけ見て終わる。来てから戻すまでに 0.5 秒ほどかかり、その間に打った字は panel へ行く
- panel のペインを続けて開いたとき (開き直しと問いなど) も 1 つ流せば足りる (来たときの控えを読む)。2 つ流しても、どちらも端末へ
  戻すだけで害は無い
- 60 分 (`--minutes N` で替える) のうちに来なければ終わる。その後に来たときは、キーボードは panel に残っている (ユーザーが端末を押せば戻る)
- 道具が `panel` を知らない (古い pjp-tools) ときは流さない (ユーザーが来たら、端末を押せば戻る)

### panel のペインを閉じる

- 閉じるのは、控えた ID を渡す形だけ。`pane.close` を pane なしで打つと、今キーボードのあるペインを閉じる。端末のペインを閉じると、
  その端末が終わる (ハブの端末なら会話ごと終わる)
- 閉じる前に、次の script で確かめる。どれかに当たれば閉じずに止まる
  - ID が空でなく、控えが読める
  - ID が控えの `summary` (今のまとめ) と違う。問いのペインを閉じるときに、まちがって今のまとめを閉じないため。開き直すときは、
    控えの `summary` を `null` にしてから古いまとめを閉じ、その後で新しいまとめを開く (「開き直す・置き場所を移す」)
  - `herdr-app ls` が読める (終了コード 0 で、何か出る)。読めないと、端末のペインかを確かめられない
  - ID が `herdr-app ls` に出ない (端末のペインでない)。panel のペインは ls に出ない。出ていれば控えが誤っている
- 形は `--pane <ID>`。`pane.close` に JSON を引用符で包んで渡したら効かず、`--pane <ID>` の形で効いた (2026-11-17)。開いている
  panel のペインを閉じると `{ "ok": true }` が返り、端末にあったキーボードは端末のままだった (2026-11-18)

```powershell
# <閉じる panel のペイン>: 問いのペインなら控えの questions、開き直すときの古いペインなら控えの closing の先頭
$c = Get-Content -Raw '<panes.json の絶対パス>' -ErrorAction SilentlyContinue | ConvertFrom-Json
$id = '<閉じる panel のペイン>'
$ls = herdr-app ls | Out-String
$lsCode = $LASTEXITCODE
if (-not $id) { '閉じるペインの ID が空。閉じない' }
elseif (-not $c) { '控えが読めない。閉じない (控えを書き直してから打つ)' }
elseif ($id -eq $c.summary) { "$id は控えの summary (今のまとめ)。閉じない" }
elseif ($lsCode -ne 0 -or -not $ls.Trim()) { "herdr-app ls が読めない ($lsCode)。閉じない" }
elseif ($ls -match "\b$([regex]::Escape($id))\b") { "$id は herdr-app ls に出る (端末のペイン)。閉じない" }
else { $o = (herdr-app do pane.close --pane $id | Out-String).Trim(); "close: $LASTEXITCODE $o" }
```

- `閉じない` で止まったら控えを書き換えず、わけを確かめる
- `close:` が 1 で `no pane "<ID>"` の error なら、もう閉じたペイン (送信で自分を閉じた問いのペインなど) として控えを書き換えて
  よい。閉じたペインの ID を渡すと、今のペイン (ハブの端末のことがある) を閉じずに `{ "error": "no pane \"<ID>\"" }` と終了コード 1
  で返った (2026-11-18)。ほかの error なら控えを書き換えずに止まり、わけを確かめる (shot でペインが残っているかを見る)。
  `pane.focus --pane` に閉じたペインの ID を渡したときは、文言の違う `{"error": "no such pane"}` で返り、キーボードは動かなかった
  (2026-11-18)

- 閉じたペインの幅は左隣のペインへ行った (2026-11-18。herdr-app 0.1.15。[まとめ | 問い | 端末] で問いを閉じると、まとめが 3/4・
  端末が 1/4 になった。[端末 | まとめ] でまとめを閉じると、端末へ行った)。同じ向きに割ったペインは入れ子にならず横に一続きで
  並ぶとみられ、閉じた幅は割った元のペインではなく左隣へ行く。問いのペインは端末の右に開くので、閉じると幅は端末へ戻り、[まとめ | 端末]
  の 1:1 に戻った (2026-11-18。問いのペインが送信で自分を閉じたときも、ハブが ID で閉じたときも。ID で閉じたときは `close: 0`
  で、端末にあったキーボードは端末のままだった)。まとめと端末の 2 つだけのタブでまとめ (左端) を閉じると、端末がタブいっぱいに
  なった
- 閉じた後に並びや幅がずれて見えても、ペインを入れ替えて直そうとしない (上の「端末を割って開く」の決まり)。直すなら「開き直す・
  置き場所を移す」で開き直す

## 出す (push)

正本を書いたら、書くたびに出す (Write・Edit・雛形のどれで書いても)。Bash でも PowerShell でも同じ字面:

```text
pjp hub panel push --scratchpad '<この会話の scratchpad の絶対パス>'
```

道具 (同じディレクトリの `pjp-mark` の `pjp mark panel '<正本>'`) がすること:

1. 正本を確かめる (「panel.json を壊さない」)。誤りがあれば、どこにも出さずに終了コード 1
2. 進み具合の木 (`work`) に、道具が引ける子と PR のうち木に無い行を、出す中身にだけ足す (正本は書き換えない。子の控えの立っている子と、
   子の報告から控えた PR。足した行は `木に足した: …` の行で出る。段も merge の札も無いので、ハブが正本に書き足す。「チケット・進み具合・PR」)
3. herdr-app の panel の写しを書く (図を herdr-app の home へ写す。写せない図は `図: …` の行) と、cc-pages の会話のトップに出す (最後の行が URL)
<!-- @host: devTracker -->
4. 足し分 (`pjp-skills`) がありチケット (`pjp.ticket`) の付いたハブでは、Q&A 節に差分があるときだけチケットの Q&A 節へ自動追記する (panel 上で × で消してもチケット側には残る。失敗しても写し更新や push 全体は止めず、次回 push・hook で再送する)
<!-- @end -->

| 出た行 | すること |
| --- | --- |
| `誤り …`・`出さない: …` (終了コード 1) | 直して打ち直す (panel には前の版が残っている) |
| `警告 …` | 次の書き込みで直す (出してはある) |
| `木に足した: …` | その行を、段と状態つきで正本の木に書く (次の push からは道具が足さない) |
| `図: … が無い` | 図を `fig\` に書いてから打ち直す |
| `note: cc-pages …` | cc-pages が無い・`panel` の無い古い cc-pages・session id が無い (Claude Code 以外の CLI) ので、cc-pages には出していない (herdr-app には出した) |
| `note: panel のまとめのペインは前の形 …` | `pjp hub panel open` を打ち直して写しのペインに移す |
<!-- @host: devTracker -->
| `ticket-qa: …` | Q&A の差分をチケットへ追記した (何もしなくてよい) |
| `!! ticket-qa: … (次回 push で再送)` | Q&A 同期が一時失敗した (herdr-app の写しは更新済み。次回の push・hook で自動再送する) |
<!-- @end -->

- 出し忘れても、ターンの終わりの hook (`pjp mark hook stop`) が、前に出した時から変わった正本を出し直す (誤りのある正本は出さない)
- 道具が `知らない panel の command: push` と出したら (pjp-tools が古い)、mod は正本を直に読む前の形なので、書くだけでよい
  (`pjp hub panel check` で確かめる)

## 開く (まとめのペイン)

panel を使えるハブ (「いつ使うか」) の会話は、一発目 (最初の返答の前) にまとめを開く (ユーザーの確認 2026-12-09。SKILL.md の
「1. 会話の始め」)。開くのは道具の 1 手で、`<…>` はこの会話の scratchpad の絶対パスに置き換える (Bash でも PowerShell でも同じ字面):

```text
pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'
```

道具がすること (前の手 (panel.json を書く・`herdr-app ls` で端末のペインを引く・「端末を割って開く」の script・控え・label) を順に打つ):

1. 使えるハブかを見る (hc の端末の中・ハブの中・mod の main.js・PATH の herdr-app と、Windows では pwsh 7.3 以降)。使えなければ「panel は使わない:
   <わけ>。返答の文だけで進める」と出して何もしない (終了コード 0)
2. もう開いているかを見る: herdr-app はこのマシンの tab のペインを mod のペインも hc の core の doc `herdr-app` に書くので、この端末へ
   向いたまとめ (mod pjp-hub-panel・props の terminal がこの端末・role summary) を探す。あれば開かない (覚えや控えだけで開くと、まとめが
   2 つになり、古い方の ID は控えから消えて閉じられなくなる)
3. 正本 `<scratchpad>\hub-panel\panel.json` が無ければ、初めの中身を書く (title は space の名前、進み具合の木 `work` の根にこの会話の行。
   この端末に label `pjp.ticket` があれば行の id にする。Q&A の節は置かない。`work` を知らない mod なら一覧の節 `prs` (チケットが
   あれば `tickets` も))。あれば書き換えない
4. 正本を出す (上の「出す (push)」)。写しが書けなければ (正本に誤りがある) 開かない (panel は開いたときに写しのフォルダを見張り始めるので、
   割る前に書く)
5. `herdr-app ls` でこの会話の端末のペインを引き、`right` に割って role `summary` で開き (props の file は写し)、`pane.swap` で端末の左へ
   移す ([まとめ | 端末] の 1:1)。ユーザーが見ている tab でキーボードが新しいペインへ動いたら前のペインへ戻す (「端末を割って開く」と同じ決まり)
6. 控え `<scratchpad>\hub-panel-panes.json` (`file` (写し)・`source` (正本)・`terminal`・`terminalPane`・`summary`・`questions`) を書き、この端末に
   label `pjp.panel` (正本の絶対パス) を付ける (「チケット・進み具合・PR」の「木の漏れの hook」の比べる先。hook が panel を開いた会話と
   見分け、出し忘れた正本を出し直す先)
7. もう開いていても、まとめのペインが正本を直に読む前の形なら、そのペイン (と同じ正本の問いのペイン) を閉じて写しで開き直す

出た行の扱い:

| 出た行 | すること |
| --- | --- |
| `panel のまとめを開いた: ペイン <ID> …` | 最後の行「返答にも 1 行で書く: まとめ … · file … · 正本 … · terminal … · 端末のペイン …」を返答に写す (scratchpad が消えたとき・会話を立て直したとき (`claude -c` など) に、会話の記録から引く。Dev Tracker を使うホストでチケットのメモに残す手は、skill の一覧に pjp-hc-hub-private があれば、その skill) |
| `panel のまとめはもう開いている (ペイン <ID>・…)。開かない` | 何もしない (欠けた控え・label・正本を埋め、正本を出し直した)。今の状況に書き直すなら「書き方」 |
| `panel のまとめ (ペイン <ID>) は前の形 (正本 … を直に読む)。閉じて、写し … を読むまとめに開き直す` | 何もしない (道具が閉じて開き直した)。問いのペインも閉じたと出たら、答えていない問いがあれば「問いを出す」の 2. |
| `!!  写し … が無いので、前の形のペインを閉じない (開き直さない)` (終了コード 1) | 前の形のペインはそのまま。正本の誤り (上の行) を直し、`pjp hub panel push` が通ってから打ち直す |
| `会話のトップ (cc-pages): <URL>` | 返答に 1 行添える (ユーザーは cc-pages でも見られる) |
| `!!  正本を出せなかった所がある (pjp mark panel):` (終了コード 1) | 下に続く道具の行を読む。`誤り …` なら正本を直して `pjp hub panel push`、`!! cc-pages …` なら cc-pages の落ち (herdr-app の写しは出ている)。ペインは写しがあれば開いている |
| `!!  写し … が無いので、まとめのペインを開かない` (終了コード 1) | 正本の誤り (上の行) を直し、`pjp hub panel push` が通ってから打ち直す |
| `見ていない tab で割った …` | 出たコマンド (`pjp hub panel refocus --scratchpad '…'`) を裏で流す (「見ていない tab で開いたとき」) |
| `!!  この端末のまとめは、別の panel.json (<file>) で開いている (ペイン <ID>)` (終了コード 1) | 「開き直す・置き場所を移す」で開き直す (古いまとめの ID は出た行のもの) |
| `panel のまとめを開いた控え (…) がある。生きているかは確かめられない (…)` | 開かない (doc を読めないので、まとめを 2 つにしない)。panel が見えないと言われたら「開き直す・置き場所を移す」 |
| `!!  まとめのペインを開けない (…)` (終了コード 1) | 控えも label も書いていない。返答の文だけで進める |
| `!!  まとめを端末の左へ移せない (…)` | まとめは端末の右に開いている (panel は使える)。返答に 1 行添える |
| `!!  label pjp.panel を付けられない (…)` (終了コード 1) | 出た文のとおり `pjp mark panel '<正本の絶対パス>'` を打ち直す (付かないと、hook が開いていない会話と読む) |
| `!!  正本 … を JSON として読めない (…)` | 「panel.json を壊さない」の「「読めない」と出たら」で直して `pjp hub panel push` |
| `!!  画面かキーボードの先が、開く前と違う (…)` | 同じ space・tab でキーボードだけが動いていれば `pane.focus` で前のペインへ戻す。space か tab が替わっていれば何も打たず、返答に 1 行書く |

- 初めの中身は title と木の根の行だけ。主題が分かったら、今の状況に書き直す (下の「書き方」と「チケット・進み具合・PR」。図を載せるなら
  その SVG を先に書く)
- `--dry-run` を付けると、読むだけで、書かず・割らずに、することを出す (Windows で確かめるとき)
- 道具が `知らない command: panel` と出したら (pjp-tools が古い。dotfiles の Windows の runner の手順 pjp-tools が置き直す)、前の手で
  開く: panel.json を先に書き、`herdr-app ls` でこの端末のペインを引き、「端末を割って開く」の script で role `summary` で開き、作った
  ペインの ID を控えの `summary` に書く (`file`・`terminal`・`terminalPane` も。`questions` は `null`)。split が `{ "error": … }` を
  返したら控えを書かず、返答の文だけで進める
- まとめのペインは、開き直すとき (下の「開き直す・置き場所を移す」) だけ閉じる。会話の終わりにも、最後の状況を出したまま残す
  (図のフォルダも消さなくてよい)

### 開いていない会話の hook

一発目に開くのを、人の注意に頼らないための hook (ユーザーの指示 2026-12-09: 集約会話で panel を開かないまま終わる会話があった)。
ハブの雛形の答え待ちの印の hook (`pjp mark hook prompt`・`stop`。SKILL.md の 1. と 8.) と同じコマンドが続けて見る (雛形の登録は
替えていないので、道具を新しくすれば作り済みの worktree でも効く)。

| hook | 知らせるとき | すること |
| --- | --- | --- |
| 最初の発言 (`prompt`) | panel を使えるハブ (mod の main.js・PATH の herdr-app と、Windows では pwsh) の、ハブの中の会話で、この端末に label `pjp.panel` が無く、子の会話でなく、この会話でまだ知らせていない | 文脈に「pjp mark hook prompt: この会話は panel … をまだ開いていない … `pjp hub panel open --scratchpad '<…>'` を打って開く」を差し込む (止めない) |
| ターンの終わり (`stop`) | 同じ (続けさせた回 (`stop_hook_active`) は見ない) | 「pjp mark hook stop: この会話は panel … を開かないままターンを終えようとしている …」の文脈で、その会話で 1 回だけ続けさせる |

- 知らせた hook は、この端末の label `pjp.panel.nudged` (`prompt`・`stop` をカンマでつなぐ) に残し、同じ hook からは二度と知らせない
  (2 回目は止めない)。`pjp mark show` に出る
- 言われたら、上の 1 手で開く。道具が断った (「panel は使わない」・開けない) なら、出た文のとおりにして、そのままターンを終えてよい
- 子の報告 (`<hc from=…>`) が最初の入力でも数える。答え待ちの印・木の漏れの文脈と同じターンに重なると、1 つの文脈にまとまって届く
- T3 Code の会話 (`HC_TERMINAL_ID` が無い)・mod の無いハブ・pwsh 5.1 しか無い Windows のハブでは何もしない

## 問いを出す

1. panel.json の questions に問いを書く (欄は下の「書き方」)。version は替えない (下の「書き方」。`role` を見ない古い mod のときは替える)
2. 問いのペインを開く。道具の 1 手 (Bash でも PowerShell でも同じ字面):

   ```text
   pjp hub panel questions --scratchpad '<この会話の scratchpad の絶対パス>' --open
   ```

   道具は hc の doc herdr-app (herdr-app が mod のペインも props ごと書く) から、この端末へ向いた role questions のペインを引く。
   この panel.json の問いのペインがあれば開かない (ハブが前に開いたものも、ユーザーがまとめの「開く」で開いたものも。問いのペインは
   1 つまで。今の問いのペインが、書き足した問いを読み直して出す)。無ければ控えの `terminalPane` のペインを割り、role `questions` で開く
   (入れ替えない。端末の半分が問いになり、[まとめ | 端末 | 問い] になる)。開く前に、写しが無いか正本より古ければ正本を出す
   (問いを書いて出し忘れても、問いのペインに出る。前の形の会話 (控えの `file` が正本) は、まとめと同じく正本を読むペインを開く)。
   どちらでも控えの `questions` を doc に合わせて書く。
   ユーザーが問いのペインを手で閉じていても、doc から消えるので、次の `--open` で開き直る

   | 出た行 | すること |
   | --- | --- |
   | `問いのペインを開いた: ペイン <ID> …` | 何もしない (控えは道具が書いた) |
   | `問いのペインはもう開いている (<ID>)。開かない` | 何もしない |
   | `見ていない tab で割った …` | 出たコマンド (`pjp hub panel refocus --scratchpad '…'`) を裏で流す (「見ていない tab で開いたとき」) |
   | `!!  panel.json … の questions が空 …` (終了コード 1) | 1. の書き込みを確かめる (問いを書いてから打つ) |
   | `!!  問いのペインを開けない (…)` (終了コード 1) | 控えは `null` のまま。返答の文の問いで進める |
   | `問いのペインを開いた控え (<ID>) がある。生きているかは確かめられない …` | doc を読めないので開かない (2 つにしない)。ユーザーから問いが見えないと言われたら `--close` してから `--open` |
   | `note: この panel.json のまとめのペインが無い …` | 開いたが、まとめが無い。下の「まとめのペインが無い」のとおり、先に「開く」 |

   - `--open` を付けずに打つと、引いて出し (`問いのペイン: <ID>` か `なし`)、控えを合わせるだけ。`!!  この panel.json の問いのペインが N 個
     ある` と出たら、`--close` で全部閉じてから `--open` で開き直す
   - 道具が `知らない panel の command: questions` と出したら (pjp-tools が古い)、前の手で開く: 控えの `questions` が `null` なら
     「端末を割って開く」の script で、控えの `terminalPane` のペインを割り、role `questions` で開き、作ったペインの ID を控えの
     `questions` に書く (split が `{ "error": … }` を返したら `null` のまま、返答の文の問いで進める)。ID があれば開かない。この手は
     ユーザーがまとめの「開く」で開いたペインを知らないので、問いのペインが 2 つ見えたら、控えに無い方をユーザーに閉じてもらう
3. 問いは返答の文にも短く書く
4. ターンを終える直前に `pjp mark asking '<問いの要旨>'` を打つ (space の一覧の会話の行に `❓` が出る。SKILL.md の 1.)。問いを
   書き足して要旨が変わったら打ち直す

- まとめのペインが無い (控えが無い・控えの `summary` が `null`・道具が `まとめのペインが無い` と出した) ときは、先に「開く」で
  まとめのペインを開いてから 2. をする
- 控えに `terminalPane` が無い (この並びより前の手順で開いた panel。まとめが端末の右にある) ときは、先に「開き直す・置き場所を移す」で
  今の並びに開き直してから 2. をする。前の並びのまま端末を割ると、[端末 | 問い | まとめ] の並びになる
- release の要る repo の PR の merge を問いのペインで聞くときは、merge の問いの次に 2 つ目の問い「merge の後に release まで行うか」を
  並べる (「チケット・進み具合・PR」の「merge の後の release の問い」)

## 答えが届いたら

- ユーザーが選んで「送信」(か問いのペインで Enter) を押すと、panel (mod) が端末の外から `hc send -- <ハブの端末> <答え>` を 1 回
  打ち、hc が答えを 1 回で貼って Enter を 1 回押す。答えは問いごとに 1 行で、問いが複数なら問いの順に改行でつながり、複数行の
  1 つの発言として届く (2 行の答えが 1 つの発言として届いた 2026-11-18。`hc send` の形でも 2026-11-27 に Windows で確かめた)。
  クリップボードは使わず、ペインのフォーカスも動かさない (ユーザーが別の space・tab にいても、画面をハブへ引き戻さない)
- 「入力欄に入れる」は貼るだけで Enter を押さない (ユーザーが書き足して送ることがある)。このときだけ、panel は答えを herdr-app の
  クリップボードに入れ (入ったかを読み返して確かめる)、ハブの端末にフォーカスを移して貼る。ユーザーのクリップボードを答えの文で
  上書きするのは、この「入力欄に入れる」だけ
- ユーザーがハブの端末に打ちかけの文を残していると、`hc send` はそれが送られるか消されるまで待つ (人の最後のキーから最長 60 秒)。
  その分だけ答えの届くのが遅れ、4 秒を超えると panel がわけと手 (入力欄の文を送るか消す。空に見えるなら端末で Enter を 1 回) を出す
- ハブの端末が確かめの画面 (許可・AskUserQuestion など。blocked) で止まっていると、`hc send` は打たずに断り (終了コード 9)、panel は
  わけを出す (答えは届かない。「入力欄に入れる」も貼らずに止まる)。ユーザーがその画面を済ませてから送り直す
- 送った後、panel は答えの文がハブの端末の入力欄に残っていないかを確かめ、残っていれば Enter だけを 2 回まで入れ直す (ハブが
  Windows の Codex だと、貼った文に続く Enter が改行として飲まれることがある。決まりは `main.js` の頭のコメントの「答えの送り方」の
  「送った後の確かめ」と隣の `send-check.js`。`pjp child send` と同じ見分け)。入れ直して届けば、送った知らせに「Enter を N 回入れ
  直した」が付く。2 回入れ直しても残れば送れなかったことにして (段の answer の印は `sent` が false のまま)、端末で Enter を押すよう
  わけを出す (答えは入力欄に残っていて、ユーザーが Enter を押すと届く)
- 問いが複数で一部だけを選んで送ると、選んだ問いの答えだけが届く。どの行がどの問いの答えかは、answer の頭 (`#12 -> …`) で読む
- 届く答えは `<hc>` の札の無い、ユーザーの発言になる (mod は端末の外から hc を打つので、hc が送り手の札を付けない)。子の
  `<hc from=…>` の文はユーザーの承認ではないが、panel から届いた答えはユーザーの答えとして扱う
- ユーザーが panel を使わず、端末で直に答えることもある。どちらでも次のとおりにする

1. 答えた問いを panel.json の questions から消す (カードが残っていると、もう一度選んで送れる)
2. 問いのペインを閉じる: `pjp hub panel questions --scratchpad '<この会話の scratchpad の絶対パス>' --close`。道具は doc から、この端末へ
   向いた role questions のペインを全部 (ユーザーがまとめの「開く」で開いたもの・古い panel.json のものも) 閉じ、控えの `questions` を
   `null` にする。問いのペインは送信で自分を閉じていることが多いが、ハブからはそれが分からない (端末で直に答えた・入力欄に入れてから
   送った・自分で閉じられなかった、のときは残っている)。もう無いペインは `問いのペイン <ID> はもう無い` と出て、それでよい。
   `!!  … を閉じられない` が出たら控えは書き換えられていないので、わけを確かめる。doc を読めないときは控えの ID を閉じる (端末のペイン・
   控えの `summary` は閉じない)。道具が `questions` を知らない (古い pjp-tools) ときは、控えの `questions` の ID を「panel のペインを
   閉じる」に通し、閉じたら (`no pane "<ID>"` も) 控えを `null` に書き直す
3. (道具が控えを書くので、手で書き直さない。前の手で閉じたときだけ、2. のとおり手で `null` にする)
4. questions にまだ答えていない問いが残っていれば、「問いを出す」の 2. の `--open` で問いのペインを開き直す
5. 答えが届いた時点で、ハブの雛形の hook (`pjp mark hook prompt`) が `❓` を外し、要旨を `pjp.asked` に移している (SKILL.md の 1.)。
   答えていない問いが残っていなければ `pjp mark answered` で `pjp.asked` を外し、残っていれば `pjp mark asking '<残った問いの要旨>'`
   で `❓` を付け直す (どちらも打たずにターンを終えると、Stop の hook が 1 回確かめさせる。hook の無い古い worktree では、`❓` を
   外すのも `pjp mark answered`)

進み具合の木の段から届く answer (ユーザーが段を押して「送る」を押した。`… -> 確かめた` など) も、同じ手 (`hc send`。
クリップボードもフォーカスも使わない) で、札の無いユーザーの発言として届く (打ちかけの文があると遅れる・blocked なら断られるのも
同じ)。問いの答えではないので上の 1.〜4. (問いのカードとペイン) は当てず、「チケット・進み具合・PR」の「段の answer (押して送る)」の
「届いたら」のとおりにする (確かめを頼んで答えを待つ印を付けていたら、5. と同じに外す)。merge の段から届く `<PR の id> -> merge して` は
同じ所の「merge の段」の「届いたら」(merge の承認として受ける。同じ PR の merge の問いを出していれば、その問いには上の 1.〜4. も当てる)。
選択肢の段から届く answer (選んだ選択肢の answer。`/` で始まるものは slash command として流れる) は、同じ所の「段の選択肢 (選んで送る)」の
「届いたら」(dotfiles を当てる段なら「dotfiles を当てる段」)。

## 開き直す・置き場所を移す

次のときは、古い panel のペイン (問いとまとめ) を閉じてから、今の端末の左にまとめを開き直す:

- 会話を立て直した (`claude -c` など) とき。控え (消えていれば、開いたときに返答に書いた 1 行) の props を今の scratchpad・
  `$env:HC_TERMINAL_ID` と比べ、違えば (panel が
  「見張れない」「ファイルが無い」と出たままのときも) すぐ開き直す。古い terminal のままだと、問いの答えがこの会話に届かない
- 会話の途中で scratchpad が使えなくなった (2026-11-17 に起きた) とき
- 控えに `terminalPane` が無く、問いを出すとき (この並びより前の手順で開いた panel。まとめが端末の右・問いがまとめの下にある)

会話が別の端末に移ったときも、同じ端末のままのときも、古いまとめがもう無いときも、同じ手で開き直す。閉じてから割るので、前の並びや
幅によらず [まとめ | 端末] の 1:1 になる (2026-11-18。指揮役のハブで、[まとめ 3/4 | 端末 1/4] からまとめを閉じ、端末を割って
入れ替えて 1:1 に戻した)。新しいまとめを開いてから古いまとめを閉じると、閉じた幅が左隣へ行くので 1:1 にならない。下の 1.〜6. は、
ユーザーが別の space を見ている間に流して通った (2026-11-18。`closing` から古いまとめを閉じて `close: 0`、割って入れ替えて
`swap: 0`、`!!` は出ず、ユーザーが戻ると [まとめ | 端末] の 1:1 だった)。ただし、戻ったときのキーボードは新しいまとめに残って
いた。見ていない間に開き直したら、「見ていない tab で開いたとき」の道具を裏で流す (5. の道具が `見ていない tab で割った` の行で出す)。

1. 前の控え (panes.json) から、古い問いとまとめのペインの ID を引く。控えが消えていれば、まとめの ID は開いたときに返答に書いた
   1 行から引く (問いのペインの ID は書いていない。下の「問いのペインの ID が分からない」)
2. 新しい置き場所 (今の scratchpad の panel のフォルダ `<scratchpad>\hub-panel\panel.json`) に正本を書く。前の正本が残っていれば、前の印 (前の
   scratchpad で `pjp hub panel marks --scratchpad '<前の scratchpad>'`) を読み、段を押した印を処理してから印の節を外して写し (印のファイルは
   写さない。新しい panel は前の印を読まないので、写す前に処理する。「段を押した印 (panel.steps.json)」・「節を消す印 (×)」)、消えていれば
   今の状況から書き直す。図 (`fig\`) も写す
3. 控えを新しい置き場所の隣 (`<scratchpad>\hub-panel-panes.json`) に書く (前の控えと同じ場所なら書き換える): `file` は写し
   (`<scratchpad>\hub-panel\herdr-app\panel.json`)、`source` は 2. の正本、`terminal` は
   `$env:HC_TERMINAL_ID`、`terminalPane` は今の端末のペイン (`herdr-app ls` で引き直す)、`summary` と
   `questions` は `null`、`closing` は 1. の ID を閉じる順 (古い問い、古いまとめ) に並べた配列 (例 `"closing": ["p21", "p20"]`)。
   `summary` を空けておくのは、
   「panel のペインを閉じる」が控えの `summary` と同じ ID を閉じないため
4. 控えの `closing` の ID を先頭から「panel のペインを閉じる」で閉じ、1 つ閉じるたびに `closing` から外して控えを書き直す。古い props
   のままでは、新しい問いが出ず、答えもこの会話に届かない。`閉じない` で止まったら、先へ進まずにわけを確かめる。古い問いのペインを
   閉じ終えるまで、古いまとめを閉じない (先にまとめを閉じると、閉じた幅の行き先がずれる)。閉じた幅は隣へ行き、まとめと端末だけの
   タブなら端末がタブいっぱいになる
5. `closing` が空になったら控えから外し、「開く」の道具 (`pjp hub panel open --scratchpad '<今の scratchpad の絶対パス>'`) で新しいまとめを
   開く (2. の panel.json は書き換えない。古いまとめが閉じ切っていないと「別の panel.json で開いている」と出て開かないので、4. を
   済ませてから打つ)。道具が無い (古い pjp-tools) ときは、「端末を割って開く」の script で、3. の `terminalPane` のペインを割り、
   role `summary` で開く
6. 道具が新しいまとめの ID を控えの `summary` に書く (script で開いたなら自分で書く)。ID と props (file・terminal) と端末のペインを、返答にも
   1 行で書く (「開く」の出た行の表の 1 行目)
7. questions に答えていない問いが残っていれば、「問いを出す」の 2. の `--open` で問いのペインを開く

- 同じ scratchpad のまま前の形 (まとめのペインが正本を直に読む) から移るときは、この手でなく `pjp hub panel open` を打ち直すだけでよい
  (道具が前の形のペインを閉じて写しで開く。閉じる間は控えの `closing` に残す)
- 会話が要約されて途中が分からなくなったら、控えを読む。`closing` が残っていれば 4. から続ける
- 古いペインが別の端末の横 (別のタブ) にあるときも、ID を渡して閉じる (別のタブのペインを ID で閉じたことは、まだ確かめていない)。
  新しいまとめは今の端末の左に開く
- 問いのペインの ID が分からない (控えが消えた・ユーザーがまとめの「開く」で開いた) ときは、1. の前に
  `pjp hub panel questions --scratchpad '<今の scratchpad の絶対パス>' --close` で、この端末へ向いた問いのペインを doc から引いて閉じる
  (古い panel.json のものも閉じる)。道具が `questions` を知らない・doc を読めないときは、ハブからは閉じられない。返答の文で、古い問いの
  ペイン (今の並びなら端末の右、前の並びならまとめの下) をユーザーに閉じてもらうよう頼み (ペインの見出しの閉じるボタンなどで)、閉じたと
  返事が来るまで古いまとめを閉じない
- 新しい panel は、選んだ答えを持ち越さない (panel.json の version は前のままでよい)。開け閉めと 🔔 は、同じ panel.json (同じパス) を
  開き直したなら panel.view.json から持ち越す。置き場所を移して panel.json のパスが替わったら初めの形に戻る (panel.view.json はハブが
  写さない)。開け閉めの覚えの無い mod (「当てる順と、古い mod のとき」) は、どちらでも持ち越さない

## 書き方

questions と sections は 1 つの正本に書く (まとめと問いの 2 つのペインが同じ写しを読み、role で出し分ける。書いたら `pjp hub panel push`)。
書くたびに、その前に段を押した印を読んで送られていない answer を処理し、消す印を読んで印の付いた節を外す (下の「段を押した印
(panel.steps.json)」・「節を消す印 (×)」)。
最小の例 (欄の意味と、ほかの節・marks の種類は `main.js` の頭のコメント。図の節は `@SKILL_DIR@/assets/panel/sections.json` から写す。
節の並びは、Q&A の節 `qa` を一番上に、その次に進み具合の木の節 `work` を置く。`qa` はユーザーの問いに初めて答えるときから置く
(下の「Q&A (ユーザーの問いへの答え)」)。`work` はいつも置く (ユーザーが × で外した後を除く。`work` を知らない mod では、代わりに
前の 3 つの節を図に描けないことの後ろに置く。下の「チケット・進み具合・PR」)):

```json
{
  "version": 1,
  "title": "ハブ: panel の × を直す",
  "updated": "11/17 15:20",
  "questions": [
    {
      "id": "merge-12",
      "short": "#12",
      "title": "dotfiles #12 を merge してよいか",
      "body": "子 E の [dotfiles#12](https://github.com/pollenjp/dotfiles/pull/12)。**CI は通った**",
      "options": [
        { "label": "merge する", "recommended": true, "answer": "#12 -> merge する" },
        { "label": "まだしない", "desc": "差分を見てから決める", "answer": "#12 -> まだ merge しない" }
      ]
    },
    {
      "id": "release-12",
      "short": "#12 release",
      "title": "dotfiles #12 の merge の後に release まで行うか",
      "body": "release の要る repo。**merge の承認とは別に聞く**",
      "options": [
        { "label": "release する", "answer": "dotfiles#12 release -> する" },
        { "label": "しない", "desc": "次の版に溜める", "answer": "dotfiles#12 release -> しない" }
      ]
    }
  ],
  "sections": [
    {
      "type": "qa", "id": "qa", "title": "Q&A",
      "items": [
        { "id": "qa-1117-1515", "q": "子 E は何を直している?", "at": "11/17 15:15", "a": "- **直しているもの**\n  - panel の mod の消す印 (×)\n- **いまの段**\n  - [dotfiles#12](https://github.com/pollenjp/dotfiles/pull/12) の merge 待ち", "open": true }
      ]
    },
    {
      "type": "work", "id": "work", "title": "チケット・進み具合・PR",
      "rows": [
        {
          "title": "panel の × を直す (この会話)", "who": "ハブ",
          "children": [
            {
              "id": "E", "title": "panel の mod を直す", "who": "子 E · <machine>/t13",
              "steps": [
                { "label": "PR", "state": "done" },
                { "label": "merge", "state": "active" },
                { "label": "当てる", "state": "todo" }
              ],
              "children": [
                { "kind": "pr", "id": "dotfiles#12", "title": "panel の mod を直す", "url": "https://github.com/pollenjp/dotfiles/pull/12", "state": "open", "ci": "pass", "note": "merge を聞いている" }
              ]
            },
            {
              "id": "F", "title": "ハブの雛形の hook を直す", "who": "子 F · <machine>/t14",
              "steps": [
                { "label": "PR", "state": "done" },
                { "label": "Windows で確かめ", "state": "active", "answer": "子 F ハブの hook を Windows で -> 確かめた" },
                { "label": "merge", "state": "todo" }
              ],
              "children": [
                { "kind": "pr", "id": "dotfiles#13", "title": "ハブの雛形の hook を直す", "url": "https://github.com/pollenjp/dotfiles/pull/13", "state": "open", "ci": "pending" }
              ]
            }
          ]
        }
      ]
    },
    { "type": "markdown", "id": "now", "title": "いま", "text": "- **待っていること**\n  - 子 E の **#12** の merge\n- **あなたに頼むこと**\n  - 下の R1 の図の **①** と **②**\n  - 子 F の直しを Windows で確かめたら、段「Windows で確かめ」を押して送る" },
    {
      "type": "image", "id": "r1", "title": "R1 中継を通して承認する (① ②)",
      "src": "fig/r1-approve.svg", "width": 460, "height": 300,
      "caption": "私が端末 A から中継を通して ssh を打つ。依頼は中継を通って 1Password へ行く",
      "marks": [
        { "kind": "flow", "x1": 128, "y1": 152, "x2": 170, "y2": 152, "speed": 32, "color": "#61afef" },
        { "kind": "flow", "x1": 290, "y1": 152, "x2": 332, "y2": 152, "speed": 32, "color": "#61afef" },
        { "kind": "pulse", "x": 140, "y": 14, "w": 180, "h": 70, "radius": 8, "period": 1600, "color": "#e5c07b" },
        { "kind": "pulse", "x": 330, "y": 14, "w": 124, "h": 70, "radius": 8, "period": 1600, "color": "#e5c07b" }
      ]
    }
  ]
}
```

- この例はチケットの無いハブの形 (図の `src` は正本のフォルダからの相対パス `fig/<名前>.svg`)。2 つ目の問い `release-12` は、release の要る repo の PR の
  merge を聞くときだけ並べる (「チケット・進み具合・PR」の「merge の後の release の問い」)。チケットのあるハブの行の形は、下の「チケット・進み具合・PR」の
  「行の種類」
- 節の `collapsed` と `done` は閉じる向きにだけ効く。新しい mod (「当てる順と、古い mod のとき」の 1 行が `済んだもの: True`) は、
  version を替えなくても panel.json に書いた時点で効く (もう出ている節にも効く。ユーザーが手で開けた節は開いたまま)。ハブが
  `collapsed` (や `done`) を外しても、閉じた節は閉じたまま (`開け閉めの覚え: True` の mod。開くのはユーザーの手だけ。下の「開け閉めの
  覚えと 🔔」)。`開け閉めの覚え: False` の mod では、外すと手で開け閉めしていない節が開く。古い mod (`済んだもの: False`) は、初めて
  読んだときと version の替わり目にしか `collapsed` を読まない
- version は初めから書き、その後は替えない (古い mod では、無いと初めから畳む節 (`collapsed`) が開いて出る)。替えて捨てるのは、選んだ
  答えとわけの字だけ (`開け閉めの覚え: True` の mod。開け閉めは残る。`開け閉めの覚え: False` の mod では、ユーザーが開いた・畳んだ
  まとめの節と進み具合の木の行も初めの状態に戻る)。選んだ答えは問いのペインごとに持ち、問いのペインは
  答えが届くたびに閉じて開き直すので、新しい問いを出すときも替えなくてよい (`role` を見ない古い mod のときだけ替える。「当てる順と、
  古い mod のとき」の 2 つ目。`work` を知らないだけの mod では替えない)
- 問いと節には、書き換えても変えない id を付ける (選んだ答えと開け閉めを id で覚えている。id の無い節は題で覚えるので、題と位置を一度に
  替えると覚えが切れる)。消す印の × は id のある節にだけ
  出るので、どの節にも付ける。印のファイルにある id は、新しい中身の節に使わない (「節を消す印 (×)」)
- 推す選択肢は先頭に置いて `recommended` を付ける (「推奨」の札が付く。書いただけでは選んだ状態にならないが、ユーザーは問いのペインの
  「全部推奨」で、推奨のある問いの推奨をまとめて選べる (送りはしない。2 つ以上付けた問いは先頭を選ぶ。`全部推奨: True` の mod。「当てる順と、
  古い mod のとき」))
- answer は「何を -> どうする」の形で、それだけで読める 1 行の文にする (例 `#12 -> merge する`。改行を入れない)。無いと
  `<short> -> <label>` になる。問いが複数なら、問いの順に 1 つ 1 行で、改行でつないだ 1 つの発言として届く (「答えが届いたら」)
- markdown の文 (markdown の節の text と問いの body) で使えたのは太字・箇条書き (空白 2 つで下げた入れ子も。親が「•」、子が「◦」で
  一段下がって出た 2026-11-19)・code の span・リンク (表は試していない)。herdr-app の mod は HTML・CSS・web view を使えない
- markdown の節の箇条書きは、太字の見出しの項目を親にし、詳細はその下に空白 2 つで一段下げた子の項目にする (ユーザーの指示
  2026-11-19。text では `"- **見出し**\n  - 詳細"`。形と数は `panel-figures.md` の「箇条書きの形」)
- 複雑な項目 (流れ・前と後・分岐・3 つ以上がかかわる) には、詳細の最後の行の後ろに絵だけの行 (`  ![説明](fig/mini-<名前>.svg)`) を
  1 行足して、ミニ絵を出せる (下の「ミニ絵」)
- リンク: markdown の文の `[字](URL)`・`<URL>`・素の URL は、押すと既定のブラウザで開く。開くのは http と https の URL だけで、
  ほかの scheme (`file:`・`mailto:` など) やパスは開かずに、panel の下の行にわけが出る。PR は字を短くして
  `[dotfiles#12](https://github.com/pollenjp/dotfiles/pull/12)` と書く (チケットのあるハブでは、チケットも `[TKT-m](<チケットの URL>)`)。図の caption にはリンクを
  書かない (caption は、panel が URL を確かめてから開く扱いの外)
- 書く手と、書いた後の確かめは上の「panel.json を壊さない」のとおり (全体を Write で書くか、Edit で直すか、ConvertFrom-Json で読んで
  直したオブジェクトを `ConvertTo-Json -Depth 20` で書く。sed や regex の置換で書き換えない。書いたら毎回 `pjp hub panel push` で確かめて出す)
- 書いたら、herdr-app が誤りを出していないかも見る (`herdr-app status | Out-String` の errors が空か)。panel の中の「読めない」は
  errors に出ないので、JSON の確かめの代わりにならない

### 済んだものを残す (小さく畳む)

済んだもの (`work`・`flow`・`tickets`・`prs` の済んだ行・済んだ話の節) は panel.json から消さずに残し、mod が小さく畳んで出す (ユーザーの指示 2026-11-27:
済んだものは消さず、邪魔にならないよう小さく畳む。字を小さくして幅を取らず、トグルを閉じた形で出す)。ハブが自分の判断で済んだものを外すことはしない。外すのはユーザーが × を付けたときだけ (「節を消す印 (×)」)。

- 進み具合の木の済んだ行 (`ticket`・`pr`・`item` すべて) と、`flow`・`tickets`・`prs` の済んだ行は外さず、状態を進めるだけ (「チケット・進み具合・PR」の「済んだ行」)。mod が見分けて小さく出し、畳める行 (`work` の `steps`・`children`・`note` あり、`flow` の `steps` あり、`tickets`・`prs` の `note` あり) は既定で 1 行に畳む
- 済んだ話の節 (済んだ話の図・説明・前の話の「いま」) は、消さずに `done: true` と `collapsed: true` を付け、前の話として下へ移す
  (type を問わない。id は替えない)。新しい mod は done の節を字を一回り小さく・色を薄く・余白を詰めて出し、畳む (version を替えなくても
  書いた時点で効く。もう出ている節に後から付けても畳む。ユーザーが手で開けた節は開いたまま)。開いても小さいまま
- 済んだ節の `done` と `collapsed` は外さない (`開け閉めの覚え: False` の mod では、外すと手で開け閉めしていない節が開く。`True` の
  mod でも、覚えの無いとき (置き場所を移して panel.json のパスが替わった・panel.view.json が消えた) は初めの形で開いて出る)
- collapsed も書くのは、done を知らない古い mod でも初めて読んだときと version の替わり目には畳むため (「当てる順と、古い mod の
  とき」の `済んだもの: False`)
- 「いま」の節を新しい話に書き直すときは、前の話の「いま」を新しい id の done の節として残す (`now` の id は今の話に使い続ける)
- 済んだ節が増えて邪魔なら、ユーザーが × を付ける。ハブから外そうとは言わない

```json
{ "type": "image", "id": "r1", "title": "R1 中継を通して承認する (済んだ)", "src": "fig/r1-approve.svg", "width": 460, "height": 300, "done": true, "collapsed": true, "marks": [] }
```

### 開け閉めの覚えと 🔔

panel のトグル (節・進み具合の木の畳める行 (`steps`・`children`・`note` のどれかを持つ `ticket`・`task`・`pr`・`item`)・`flow` の `steps` を持つ行・`tickets` と `prs` の `note` を持つ行・Q&A の項目・メモの `detail` を持つ項目) の開け閉めは、mod がトグルごとに覚えて写しの隣の panel.view.json に控える
(ユーザーの指示 2026-11-28: 重い節はわざと閉じていることがあるので、閉じたトグルは閉じたまま中身を書き換え、書き換えたことを
トグルに出す。どのトグルにも開け閉めのボタンを置く)。
`開け閉めの覚え: True` の mod (「当てる順と、古い mod のとき」) の振る舞いで、正は `main.js` の頭のコメントの `// 開け閉めの覚え:` の所
(ここには写さない)。

- 閉じて見えているトグルは、ハブがどう書き換えても閉じたまま (version を替える・`collapsed` や `done` を外す・行が動き出す・Q&A の
  項目の `open` を true にする、のどれでも)。開くのはユーザーの手だけで、ハブから開く手は無い
- 初めて出るトグルは今までの初めの形 (`collapsed`・`done`・済んだ行・Q&A の `open`)。手で開けていない開いたトグルは、ハブが閉じる向きに
  書くと閉じる (`collapsed`・`done` を付ける・行が済む・`open: false`・Q&A の頭に項目を足す)。ユーザーが手で開けたものは開いたまま
- 🔔: 閉じたまま中身が変わったトグルの頭 (▸ の後ろ。行は ID や label の前) に出る。ポインタを載せると「閉じている間に中身が変わった
  (開くと消える)」。開くと消える。`collapsed`・`done`・`open` だけの変化は数えない。ハブが閉じる向きに書いたのと同じ書き込みで中身も
  変わったトグルには出ない (済んだ行が閉じるたびに 🔔 が付かないように)。閉じた節の中の閉じた行が変わると、節にも行にも出る。
  字は mod の定数 `NEW_MARK` で、豆腐になる版では ● などに替わっている
- 開け閉めのボタン: 英語のボタンが、動詞ごとに束ねた形 `Expand [all] [1 level]`・`Collapse [all] [1 level]` でいつも出ている (押す 1 手で
  効く。動詞は字だけで、押せるのは `all` と `1 level`。ユーザーの指示 2026-11-28: 開け閉めのボタンは押して出す形にせずいつも出し、ボタンの
  字は日本語より分かりやすい英語にし、動詞の隣に all と 1 level の 2 つを並べる形にそろえる)。ポインタを載せると、全部の字 (`Expand all`・
  `Collapse 1 level` など) と、何を開け閉めするかが出る。ユーザーへの文では、押すボタンを全部の字 (`Expand all` など) で書く
  - 出る所: 子のトグルを持つトグル (畳める行を下に持つ `work`・`flow`・`tickets`・`prs` の節か Q&A の項目を持つ節・`detail` を持つメモ項目がある節・畳める行を下に持つ木の行) の頭の行 (節は題の後ろ・× の左、
    木の行は ID・札・題・who の後ろに右寄せ) と、panel の上の帯 (題と更新の時刻の行の下の 1 行に右寄せ)。子のトグルの無いトグル
    (markdown・図などの節・畳める行の無い節・Q&A やメモの項目) には出ない
  - all: そのトグルと、その下の全部のトグルを開く・閉じる。上の帯は、全部の節と、その中の行・項目
  - 1 level: `Expand 1 level` はそのトグルと直下の子のトグルを開き、`Collapse 1 level` は直下の子のトグルを閉じる (そのトグルは今のまま)。
    孫より下は今のまま。上の帯は全部の節を開く・閉じる (中の行と項目は今のまま)
  - 束ねた形は、上の帯もトグルの行も、ペインの幅によらず同じ。入らなければ動詞の組ごとに次の行へ回る
  - ボタンを押しても、ボタンのあるトグルそのものを押したことにはしない。ボタンで開け閉めしたものは手で開け閉めしたとみ、開いたトグルの
    🔔 は消える
- 覚えは、同じ panel.json ならペインを開き直しても (herdr-app を上げ直しても) 残る。version を替えて捨てるのは選んだ答えとわけの字だけ

ハブがすること:

- panel.view.json は読みも書きもせず、消さない (消すと次の読み直しで初めの形から覚え直す)。panel.json の書き方は今までどおり
- 節・行・項目の id を書き換えない。id の無いトグルは題で覚え、題か位置が同じなら id が付いても覚えを引き継ぐ。題と位置を一度に替えると
  別のトグルとみて初めの形に戻るので、id を足す書き込みでは題も並びも変えない
- ユーザーに見てほしい中身を閉じたトグルに書いても、開こうとしない (開けない)。🔔 が付くので、要れば端末の返答で「panel の <節の題> を
  開いて」と頼む
- ユーザーに 🔔 や開け閉めのボタン (`Expand all` など) の意味を聞かれたら、上のとおり答える (Q&A に書く)。ボタンの名前は英語の字の
  まま書く。`英語のボタン: False` の mod (「当てる順と、古い mod のとき」) なら、印は 🆕、ボタンは上下の山のアイコンと帯として答える

## 節を消す印 (×)

まとめのペインの、id のある節の右上には × が出る。ユーザーが押すと、その節に「次の更新で消す」印が付き (点線の枠・題の
取り消し線・「次の更新で消える」の字)、「戻す」を押すと外れる。ハブは次に panel.json を書くときに、その節を外す (ユーザーの指示
2026-11-18: もう出し続けなくてよいものを消すよう指示でき、次に panel を書き直すときに消える)。
問いのペインには出ない。Q&A とメモの節では、節の × のほかに項目ごとにも × が出る (ユーザーの指示 2026-11-23: トグル 1 つごとに
消す指示を出せるボタンを置く)。項目の印も同じファイルの `dismissed` に、項目の id で書かれる (`section` に節の id も)。

- 印は panel (mod) がペインの読むファイル (写し) の隣の `panel.dismiss.json` (名前の `.json` を `.dismiss.json` に替えた名前) に書く。
  印が付くまでファイルは無い。ハブは `pjp hub panel marks --scratchpad '<この会話の scratchpad の絶対パス>'` で読む (写しのパスを知らなく
  てよい。前の形のペインなら正本の隣を読む)。見るのは `dismissed` の各要素の `id` だけ (ほかの欄と形の正は `main.js` の頭のコメント)
- panel.json はハブだけが書き、印のファイルは panel だけが書く。ハブは印のファイルを書き換えず、消さない (外した節の印は panel が消す)
- 印が付いただけでは書き直さない。外すのは、ほかのわけ (問いを足す・子の報告で段を進めるなど) で次に panel.json を書くとき

ハブは panel.json を書くたびに、その前に (段を押した印を読んで処理した後で。下の「段を押した印 (panel.steps.json)」。消す印より先に
するのは、× で外す節 (進み具合の木) の段を押した印も拾うため):

1. 印のファイルを読む (無ければ印は無い)
2. 印の id の節を外し、残った Q&A の節 (`qa`) とメモの節 (`memo`) の `items` からも印の id の項目を外して書く
3. 同じ話の新しい中身を続けて出すなら、印のファイルに無く、その会話でまだ使っていない別の id にする (`now` に印があれば `now-2`、
   その次は `now-3`。mod は開け閉めと 🔔 を id で覚えて panel.view.json に残すので、使った id に戻すと前の閉じた形と 🔔 が戻る)。印の付いた id の節は、印がある間は出ない。同じ中身を別の id で出し直さない
   (ユーザーが消した節が戻る)。進み具合の木 (`work` を知らない mod では子の進み具合と一覧の節) に印が付いたときは、下の「行を
   貯める節に × が付いたら」。Q&A の節そのものに印が付いたときは、「Q&A (ユーザーの問いへの答え)」の「消す印」

```powershell
# 埋めるもの: <この会話の scratchpad の絶対パス>。$panel は書く中身 (今の正本を ConvertFrom-Json で読んで直したもの)
$sp = '<この会話の scratchpad の絶対パス>'
$marks = $null; if ((pjp hub --help | Out-String).Contains('pjp hub panel marks')) { $marks = pjp hub panel marks --scratchpad $sp | Out-String | ConvertFrom-Json }
$ids = @(); if ($marks) { $ids = @($marks.dismissed | ForEach-Object { $_.id }) }
else { $dismiss = (Join-Path $sp 'hub-panel\panel.json') -replace '\.json$', '.dismiss.json'; if (Test-Path $dismiss) { $ids = @((Get-Content -Raw $dismiss | ConvertFrom-Json).dismissed | ForEach-Object { $_.id }) } }
"印: $($ids -join ', ')"
# id の無い節は残す。panel は id の大文字小文字を区別するので -cnotin で比べる
$panel.sections = @($panel.sections | Where-Object { -not $_.id -or $_.id -cnotin $ids })
# Q&A・メモの節の項目も、印の id のものを外す (項目の印は、項目の id で書かれる)。items の無い・null の節は触らない (欄の無い節へ代入すると
# 例外になり、null を pipeline に流すと [null] になって mod が中身の無い項目を出す)。id の無い項目は残す
foreach ($s in $panel.sections) {
    if (($s.type -eq 'qa' -or $s.type -eq 'memo') -and $null -ne $s.items) { $s.items = @($s.items | Where-Object { -not $_.id -or $_.id -cnotin $ids }) }
}
```

- Write で書くときは、`印:` の行に出た id の節と Q&A・メモの項目を書かない
- 外し忘れても、印の後に写しの中身が変わると、panel はその節を出さない (キーの順と空白は比べない)。ただし外さずに同じ id へ
  新しい中身を書くと、印がある間はユーザーに見えないままになる
- ユーザーが「戻す」を押した節は、印のファイルから消えるので、次に書いても残る

### 行を貯める節に × が付いたら

進み具合の木 (`work`。`work` を知らない mod では子の進み具合 `flow` と一覧 `prs`・`tickets`) は、済んだ行も残して行を貯める節。
ユーザーがこれに × を付けたら、次に書くときにほかの節と同じく外し、その後は:

- 今の panel.json が記録になる。置いたはずの節 (進み具合の木と一覧は panel を初めて書くときから、子の進み具合は最初の子を立てた
  ときから置く) が無ければ、× で外したものとみる (ほかに無くなるわけは無い)。印のファイルは記録にならない (外した節の印は、次の
  読み直しで panel が消す)
- 新しい行 (「チケット・進み具合・PR」の表で行を足すもの: 新しい子・子の PR・成果物の行・関連の行。`work` を知らない mod では
  新しい子のチケットも) が来たときだけ、その行だけで節を置き直す。外した行は戻さない。id は印のファイルに無く、その会話でまだ
  使っていないもの (`work` → `work-2` → `work-3`。mod は開け閉めと 🔔 を id で覚えて panel.view.json に残し、使った id に戻すと前の
  閉じた形と 🔔 が戻るので、使った id に戻さない) にし、title は同じにする
- 進み具合の木を置き直すときは、新しい行を根の行にし、上の行 (ハブや子の行) は戻さない。PR の行なら、どの子の
  PR かを `note` に書く (`子 E`。チケットがあれば `子 E · TKT-m`)。その後に来る、その行の下の行 (置き直した子の PR など) は、その行の `children` に足す
- 状態が進んだだけ (段・CI・merge。チケットがあれば Status と、子のチケットの ID が分かったときも) では置き直さない。状態を進める
  ときは、今の rows にある行だけを直す (無い行は足さない)
- × は「今並んでいる行は、もう見なくてよい」と読む。新しい子・PR・チケットは、ユーザーがまだ見ていないので出す (進み具合の木を
  いつも置くわけ)。外した行まで戻すと × を打ち消し、状態が進むたびに置き直すと × がすぐ効かなくなる

## 段を押した印 (panel.steps.json)

ユーザーが進み具合の木の answer のある段を押す (①) と、mod は段の下に「送る」「やめる」を出し、印のファイルに「押した」印を書く。
「送る」(②) で送れたら印の `sent` を true にし、「やめる」で印を外す。① だけで ② を押さずに別の話へ移ると、`sent` が false の印が
残る。ハブはそれを、× の消す印と同じく次に panel.json を書くときに読み、「ユーザーがその answer を送った」とみなして処理する
(ユーザーの補足 2026-11-24: ① だけで ② を押さずに別の話へ移ったときも、× を押したときと同じく次の書き直しで
処理する)。answer の書き方と、届いたときの処理は「チケット・進み具合・PR」の「段の answer (押して送る)」。

- 印は panel (mod) が写しの隣の `panel.steps.json` (名前の `.json` を `.steps.json` に替えた名前) に書く。印が付くまでファイルは無い。
  ハブは `pjp hub panel marks` の `pressed` で読む。形の正は `main.js` の頭のコメント。ハブが見るのは `pressed` の各要素の `section` (work の節の id)・`label`・
  `answer`・`sent` で、`row` (行の id。id の無い行では mod が決める木の中の位置の字) は見ない
- 印のファイルは panel だけが書き、ハブは読むだけ (書き換えず、消さない)。panel は、同じ段 (section・row・label) で answer の同じもの
  が panel.json から無くなった印を外す (panel.json を読めた読み直しのたび)。ハブが段を done にして answer を外せば、印も消える。id の無い
  行 (ハブの行・成果物の行など) の row は木の中の位置なので、前に行を足す・並べ替えると、その前に押された印も外れる (書く前に拾うわけの 1 つ)
- `sent` が true の印は数えない (answer はもう端末に届いていて、届いた発言の方で処理する)。拾うのは `sent` が true でない印 (② で
  送れなかったとき (ハブの端末が blocked で `hc send` が断った・hc が止まった・Enter を入れ直しても answer が入力欄に残ったなど) も、
  panel は `sent` を true にしないので、押しただけの印として拾う。入力欄に残った answer が後からユーザーの Enter で届いても、処理した段は
  もう answer を外してあるので、二重に処理しない)
- 拾うのは、今の panel.json の、印の `section` と同じ id の work の節の木 (深さを問わず) に、label と answer の同じ段がある印だけ。
  段が無い・answer が違う印は、もう処理したか書き換えた段のもので、拾わない (panel が外す)。処理した段は answer を外して書くので、
  panel が印を外す前にもう一度読んでも、二重に拾わない
- answer の無い merge の段 (「段の answer (押して送る)」の「merge の段」) の印の answer は、mod が作った字で、panel.json には無い。下の「拾う」手は、
  その段にも mod と同じ決まりで answer を作って比べる (関数 `Get-StepAnswer`)。PR の行の state を書き換えた (merged にした・draft に戻した・
  PR を足した) 後は作る字が替わり、前の印は当たらない (panel が外す)
- 選択肢の段 (「段の answer (押して送る)」の「段の選択肢 (選んで送る)」) の印は拾わない。その印は `choices` (選択肢の answer の並び) を持ち、
  `answer` は送れたときだけ選んだ answer (`sent` が true)、ほかは空の字。`sent` が false の印は、段を押して箱を開いただけで選んでいない
  (選ばずに離れた・選んだが送れなかった) ので、ユーザーは何も選んでいないとみる (answer の段の ① と違い、どれを送るつもりだったかが
  分からない。`/pjp-dotfiles-apply-all` のような重い操作を、届いていない印から流さない)。下の「拾う」手は、空の `answer` に当たる段が無いので、
  手を変えずにこの印を拾わない。panel は、段の `choices` の answer の並びが替わった・`choices` が外れた印を外す
- 拾った段を、この往復でもう処理していれば (端末で「確かめた」と直に言われた・段から answer が届いた。② で送った直後で、panel が `sent` を
  書く前に読んだときも)、印では二度処理しない (済にする手には入れる)。panel.json はまだ書いていないので、その段の answer は残っていて、
  印が当たる
- この往復の発言が、印の段について別のこと (うまくいかない・まだ確かめていない) を言っていれば、発言に従い、印は処理しない (段は発言の
  とおりに進め、answer を外す。answer が無くなれば panel が印を外す)
- 印で処理したら、返答に 1 行足す:「panel で押した段を受けた: <answer>」(ユーザーは ② を押していないので、届いたかを知らない。Q&A に
  答えた往復でも、Q&A の 1 行とは別の行に足す。端末の発言で処理した段の印には足さない)
- 印が付いただけでは書き直さない。拾うのは、ほかのわけで次に panel.json を書くとき (消す印と同じ)

ハブは panel.json を書くたびに、その前に (消す印で節を外す前に):

1. 下の「拾う」手で、拾う印の answer を出す (読むだけ。印のファイルが無ければ 0 件)
2. 出た answer を 1 つずつ、端末に届いたときと同じに処理する (「段の answer (押して送る)」の「届いたら」)
3. 書く中身で、処理した answer の段を done にして answer を外す (下の「済にする」手。Write で書くなら、その段を done にし、answer の欄を
   書かない)。そのあと消す印を読んで節を外し (「節を消す印 (×)」)、書く

<!-- dotfiles-ref.LINT.IfChange(merge-answer) -->
```powershell
# 拾う。埋めるもの: <この会話の scratchpad の絶対パス>。読むだけ (正本も印のファイルも書かない)
$sp = '<この会話の scratchpad の絶対パス>'
$file = Join-Path $sp 'hub-panel\panel.json'
$panel = Get-Content -Raw $file | ConvertFrom-Json
$marks = $null; if ((pjp hub --help | Out-String).Contains('pjp hub panel marks')) { $marks = pjp hub panel marks --scratchpad $sp | Out-String | ConvertFrom-Json }
$pressed = @(); if ($marks) { $pressed = @($marks.pressed | Where-Object { $_ -and $_.sent -ne $true }) }
else { $stepsFile = $file -replace '\.json$', '.steps.json'; if (Test-Path $stepsFile) { $pressed = @((Get-Content -Raw $stepsFile | ConvertFrom-Json).pressed | Where-Object { $_ -and $_.sent -ne $true }) } }
# 行 $r と、その下 (深さを問わず) の open の PR の id を、木の順に重ねずに $ids へ足す (draft は数えない。answer に入れられない字の id は数えない)
function Add-OpenPrIds($r, $ids) {
    if (-not $r) { return }
    $id = "$($r.id)".Trim()
    if ("$($r.kind)".Trim().ToLowerInvariant() -ceq 'pr' -and "$($r.state)".Trim().ToLowerInvariant() -ceq 'open' -and $id -ne '' -and
        $id -notmatch '[\x00-\x1f\x7f\x85\u2028\u2029''"\u2018-\u201e`$]' -and -not $ids.Contains($id)) { $ids.Add($id) }
    foreach ($c in @($r.children)) { Add-OpenPrIds $c $ids }
}
# 段の answer。ハブが書いた answer が無い active の段 merge は、mod と同じく下の open の PR から作る (作れなければ $null)
function Get-StepAnswer($r, $st) {
    if ($st.answer -is [string] -and $st.answer.Trim() -ne '' -and $st.answer -notmatch '[\x00-\x1f\x7f\x85\u2028\u2029]') { return $st.answer }
    if ("$($st.label)".Trim().ToLowerInvariant() -cne 'merge' -or $st.state -cne 'active') { return $null }
    $ids = [System.Collections.Generic.List[string]]::new()
    Add-OpenPrIds $r $ids
    if ($ids.Count -eq 0) { return $null }
    return "$($ids -join '・') -> merge して"
}
# 送っていない印ごとに、同じ id の work の節の木 (深さを問わず) から、label と answer の同じ段を探す (row は見ない)
$hits = @()
foreach ($m in $pressed) {
    $queue = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in @($panel.sections | Where-Object { $_ -and $_.type -eq 'work' -and $_.id -ceq $m.section })) {
        foreach ($r in @($s.rows)) { if ($r) { $queue.Enqueue($r) } }
    }
    $found = $false
    while (-not $found -and $queue.Count -gt 0) {
        $r = $queue.Dequeue()
        $found = @(@($r.steps) | Where-Object { $_ -and "$($_.label)" -ceq $m.label -and (Get-StepAnswer $r $_) -ceq $m.answer }).Count -gt 0
        foreach ($c in @($r.children)) { if ($c) { $queue.Enqueue($c) } }
    }
    if ($found -and $hits -cnotcontains $m.answer) { $hits += $m.answer }
}
"押した印 (送っていない): $($hits.Count) 件"
$hits | ForEach-Object { "  $_" }
```
<!-- dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-hub-panel/merge-step.js:merge-answer) -->

```powershell
# 済にする。書く手の中で、$panel (書く中身) を読んだ後・消す印で節を外す前に置く。埋めるもの: 処理した answer (1 つずつ一重引用符で)
$done = @('<処理した answer>')
# work の節の木 (深さを問わず) の段のうち、answer か choices の answer のどれかが $done にあるものを done にし、answer と choices の欄を外す
# (同じ answer の段がいくつあっても全部。choices の同じ answer を 2 つの段に書くのは、届けば両方が済むときだけ)
$n = 0
$hit = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
$queue = [System.Collections.Generic.Queue[object]]::new()
foreach ($s in @($panel.sections | Where-Object { $_ -and $_.type -eq 'work' })) { foreach ($r in @($s.rows)) { if ($r) { $queue.Enqueue($r) } } }
while ($queue.Count -gt 0) {
    $r = $queue.Dequeue()
    foreach ($st in @($r.steps)) {
        if (-not $st) { continue }
        $as = @(if ($st.answer) { $st.answer }; if ($st.choices) { @($st.choices) | Where-Object { $_ } | ForEach-Object { $_.answer } })
        $m = @($as | Where-Object { $_ -is [string] -and $_ -cin $done })
        if ($m.Count -gt 0) {
            $st | Add-Member -NotePropertyName state -NotePropertyValue 'done' -Force
            $st.PSObject.Properties.Remove('answer')
            $st.PSObject.Properties.Remove('choices')
            $m | ForEach-Object { [void]$hit.Add($_) }
            $n++
        }
    }
    foreach ($c in @($r.children)) { if ($c) { $queue.Enqueue($c) } }
}
"済にした段: $n (渡した answer: $($done.Count)。段の見つかった answer: $($hit.Count))"
# 段の見つからない answer があれば、ここで止めて書かない (字の写し違い・$panel を読んでいない call で流した)
$miss = @($done | Where-Object { -not $hit.Contains($_) })
if ($miss.Count -gt 0) { throw "済にする段が見つからない answer: $($miss -join ' / ')。answer の字を panel.json の段と見比べる" }
```

- 「済にする」手は、段から届いた answer・端末で直に言われたことを処理したときも同じに使う (届いた answer の字を `$done` に入れる。直に
  言われたときは、その段の answer の字)
- answer の無い merge の段から届いた `… -> merge して` は `$done` に入れない (段に answer が無いので見つからずに止まる)。その段は、merge した
  ときに PR の行と一緒に進める (「段の answer (押して送る)」の「merge の段」の「届いたら」)
- 処理できなかった印 (子に頼めなかったなど) の段は済にしない (answer が残り、印も残って、次に書くときにまた拾う)。わけは返答に書く
- 止まったら (`済にする段が見つからない answer: …`)、`$done` の字を panel.json の段の answer と見比べて直す (全角と半角の括弧の違いなど)。同じ
  往復でもう済にして書いた段の answer と、段がもう無い answer (前の書き込みで × の節ごと外した後など) は、`$done` に入れない
- Q&A の「項目を足す」雛形のように panel.json を読み直して書く手では、`$panel` を読んだ直後に「済にする」手を足して流す

## Q&A (ユーザーの問いへの答え)

ユーザーの問い (知りたいこと・確かめたいこと) への答えは、まとめのペインの Q&A の節 (`qa`) に項目を 1 つ足して書く。端末の返答は
「panel の Q&A に答えた: <問いの要旨>」の 1 行だけにする (ユーザーの指示 2026-11-23: herdr-app では、ユーザーの問いへの答えがほかの子の
返答と重なり、どこで答えたかが分からなくなるため。答えは panel の Q&A の節の項目 1 つにトグルの形で書き、トグル 1 つごとに消す指示を
出せるボタンを置く)。1 つの項目が、
ユーザーの問い 1 つとハブの答え 1 つ。mod は項目ごとに開け閉め (▸・▾) と × を出し、節の題の後ろに出している項目の数を「(N)」で足す。

- Q&A にしないもの: 頼みごと (作業の依頼)・承認・ハブの問いへの答え・子の報告の取り次ぎ。これらは今までどおり端末と問いのペイン
- 1 つの発言に問いと頼みごとが混ざっていれば、問いの分だけを Q&A に書き、頼みごとは端末で受ける
- 欄の意味と mod の出し方の正は、配った `main.js` の頭のコメントの `// Q&A (type "qa"):` の所 (ここには写さない)。qa を知らない mod
  (「当てる順と、古い mod のとき」の 1 行が `qa: False`) では、下の「qa を知らない mod のとき」で書く

### 置き場所と項目の書き方

- 節はまとめのペインの一番上 (進み具合の木 `work` の上) に 1 つだけ置く。初めの id は `qa`、title は `Q&A`。ユーザーの問いに初めて
  答えるときに置く (問いの無い会話では置かない)
- 新しい問いの項目を `items` の頭に足して開き (`open: true`)、前の項目は畳む (`open: false`)
- 項目の欄:
  - `id`: `qa-<MMdd-HHmm>` (答えを書き始めた時刻。同じ分に 2 つ目なら `-2`、3 つ目なら `-3` を足す)。`MMdd` の 4 桁を挟むので、節の
    id (`qa`・`qa-2`) とは重ならない。書き換えても変えない (mod は開け閉めと × を id で覚えている)
  - `q`: 問いの要旨 (短ければユーザーの原文のまま)。mod が頭に「Q.」を付けるので、`q` には付けない
  - `at`: `MM/dd HH:mm` (JST。`id` と同じ時刻)。PowerShell では書式の `/` を `\/` と書く (`ToString('MM\/dd HH:mm')`)。素の `/` は
    culture の日付の区切りに替わり、ja-JP の pwsh では `11-23 10:42` になった (2026-11-23)
  - `a`: 答えの markdown。markdown の節と同じに出る (リンク・ミニ絵・入れ子の箇条書き)。太字の見出しの項目を親にし、詳細を一段
    下げた子の項目にする今の流儀 (「書き方」と `panel-figures.md` の「箇条書きの形」)。図が要れば、項目の下にミニ絵を付けるか
    (「ミニ絵」)、図の節を Q&A の下に置いて `a` からその節の題を指す
  - `open`: 初めに開くか。boolean でないと 1 つ目だけ開く。開け閉めは mod が id で覚える (`開け閉めの覚え: True` の mod)。閉じている
    項目は、`open` を true にしても閉じたまま。初めの形で開いた項目は `open: false` で閉じ、ユーザーが手で開けた項目は開いたまま
    (「開け閉めの覚えと 🔔」。正は `main.js` の頭のコメント)
- 調べるのに時間がかかる問いは、先に `a` を `- **調べている**\n  - <何を調べているか 1 文>` にした項目を置き、端末にも 1 行
  (「panel の Q&A で調べている: <問いの要旨>」) を返す。答えが出たら、同じ id の項目の `a` を書き換え (id・`q`・`at` は変えない)、
  端末に「panel の Q&A に答えた: <問いの要旨>」を返す。ユーザーが調べている間に項目を閉じていたら、閉じたまま頭に 🔔 が出る
  (開き直さない。端末の 1 行が知らせになる)
- 済んだ項目は消さずに残す。要らなくなればユーザーが × を付ける

最小の例 (panel.json の `sections` の頭):

```json
{
  "type": "qa", "id": "qa", "title": "Q&A",
  "items": [
    {
      "id": "qa-1123-1042", "q": "子 B の PR はもう merge できる?", "at": "11/23 10:42",
      "a": "- **まだ**\n  - [dotfiles#34](https://github.com/pollenjp/dotfiles/pull/34) の CI が走っている\n- **済んだら**\n  - panel の問いで merge してよいかを聞く",
      "open": true
    },
    {
      "id": "qa-1123-1015", "q": "panel の × はいつ消える?", "at": "11/23 10:15",
      "a": "- **次に panel を書き直すとき**\n  - 印を付けただけでは消えない\n  - 戻すを押せば印が外れる",
      "open": false
    }
  ]
}
```

### 項目を足す (PowerShell の雛形)

印を読んで節と項目を外し、Q&A の節を一番上に置き、新しい項目を頭に足して前の項目を畳み、書く前に JSON を確かめる。答えの markdown は
here-string (`@'` と `'@` の行で挟む) に書く (改行をそのまま書ける)。

```powershell
# 埋めるもの: <この会話の scratchpad の絶対パス>・<新しい節の id>・<問いの要旨>・答えの markdown
# <新しい節の id>: Q&A の節が無いときに作る節の id。Q&A の節に × が付いていなければ qa、付いた後は qa-2・qa-3 と、印に無く
#                  その会話でまだ使っていない id
$sp = '<この会話の scratchpad の絶対パス>'
$file = Join-Path $sp 'hub-panel\panel.json'
$a = @'
- **見出しの項目**
  - 詳細 (1 文)
'@
$marks = $null; if ((pjp hub --help | Out-String).Contains('pjp hub panel marks')) { $marks = pjp hub panel marks --scratchpad $sp | Out-String | ConvertFrom-Json }
$ids = @(); if ($marks) { $ids = @($marks.dismissed | ForEach-Object { $_.id }) }
else { $dismiss = $file -replace '\.json$', '.dismiss.json'; if (Test-Path $dismiss) { $ids = @((Get-Content -Raw $dismiss | ConvertFrom-Json).dismissed | ForEach-Object { $_.id }) } }
"印: $($ids -join ', ')"
$panel = Get-Content -Raw $file | ConvertFrom-Json
# 印の節を外し、残った Q&A・メモの節から印の項目を外す
$panel.sections = @($panel.sections | Where-Object { -not $_.id -or $_.id -cnotin $ids })
foreach ($s in $panel.sections) {
    if (($s.type -eq 'qa' -or $s.type -eq 'memo') -and $null -ne $s.items) { $s.items = @($s.items | Where-Object { -not $_.id -or $_.id -cnotin $ids }) }
}
$qa = @($panel.sections | Where-Object { $_.type -eq 'qa' })[0]
if (-not $qa) { $qa = [pscustomobject][ordered]@{ type = 'qa'; id = '<新しい節の id>'; title = 'Q&A'; items = @() } }
# items の欄が無い・null の節は空の配列にそろえる ($null を下の pipeline に流さない)
if ($null -eq $qa.items) { $qa | Add-Member -NotePropertyName items -NotePropertyValue @() -Force }
# 項目の id: 答えを書き始めた分。同じ分の項目 (印のものも) があれば -2・-3 を足す
# at・updated の / は字のまま (\/) にする。.NET の書式の / は culture の日付の区切りで、ja-JP の pwsh では - になった (2026-11-23)
$now = Get-Date
$base = 'qa-' + $now.ToString('MMdd-HHmm')
$used = @($qa.items | ForEach-Object { $_.id }) + $ids
$id = $base; $n = 2; while ($id -cin $used) { $id = "$base-$n"; $n++ }
# 前の項目を畳み、新しい項目を頭に足す
foreach ($it in @($qa.items)) { $it | Add-Member -NotePropertyName open -NotePropertyValue $false -Force }
$item = [pscustomobject][ordered]@{ id = $id; q = '<問いの要旨>'; at = $now.ToString('MM\/dd HH:mm'); a = $a.Trim(); open = $true }
$qa.items = @($item) + @($qa.items)
# Q&A の節を一番上に (その次に進み具合の木)
$panel.sections = @($qa) + @($panel.sections | Where-Object { $_.type -ne 'qa' })
$panel.updated = $now.ToString('MM\/dd HH:mm')
$json = $panel | ConvertTo-Json -Depth 20
[System.Text.Json.JsonDocument]::Parse($json).Dispose()   # 読めなければ例外が出て、下の書き込みまで進まない
Set-Content -LiteralPath $file -Value $json -Encoding utf8NoBOM
# 書いた後に確かめて出す (「panel.json を壊さない」)
$help = pjp hub --help | Out-String
if ($help.Contains('pjp hub panel push')) { pjp hub panel push --scratchpad $sp | Out-String; if ($LASTEXITCODE -ne 0) { throw "panel.json の欄に誤りか、出せない所がある (上の行を直す)" } }
elseif ($help.Contains('pjp hub panel check')) { pjp hub panel check $file | Out-String; if ($LASTEXITCODE -ne 0) { throw "panel.json の欄に誤り (上の行を直す)" } }
else { [System.Text.Json.JsonDocument]::Parse((Get-Content -Raw -LiteralPath $file)).Dispose() }
"足した: $id"
```

- 調べ終えて `a` を書き換えるときは、上の雛形の「前の項目を畳み」から「Q&A の節を一番上に」の前までを、次の 1 行に替えて流す
  (`<項目の id>` は足したときに出た id): `@($qa.items | Where-Object { $_.id -ceq '<項目の id>' }) | ForEach-Object { $_.a = $a.Trim() }`。
  項目に × が付いていて外れたなら、書き換えずに新しい項目として足す
- 雛形は panel.json を読み直して書くので、ほかの節を直す書き込みと同じ回にまとめるなら、`$panel` を直してから同じ確かめで書く
- 雛形は消す印だけを読む。流す前に「段を押した印 (panel.steps.json)」の「拾う」手を流し、拾った answer を処理したら、`$panel` を読んだ
  直後に「済にする」手を足して流す
- 書いたら `herdr-app status | Out-String` で errors が空かを見る (「書き方」)

### 消す印

- 項目の × の印は、`panel.dismiss.json` の `dismissed` に項目の id で書かれる (`section` に節の id も)。次に panel.json を書くときに、
  その項目を `items` から外す (上の雛形と「節を消す印 (×)」の雛形が外す)。外した項目の id は使い直さない
- Q&A の節そのものに × が付いたら、節ごと外す。次の問いでは、新しい id (`qa-2`・`qa-3`。印のファイルに無く、その会話でまだ使って
  いないもの) の節を作り、その問いの項目だけを置く。外した項目は戻さない
- 項目が全部外れて `items` が空になった節は、そのまま置いておく (次の問いで項目を足す)

### qa を知らない mod のとき

配った mod の頭のコメントに `// Q&A (type "qa"):` が無い (「当てる順と、古い mod のとき」の 1 行が `qa: False`) 間は、1 つの問いを
1 つの markdown の節にする。節の畳み (▸・▾) と × がそのまま使える。

- id は項目と同じ `qa-<MMdd-HHmm>`、title は `Q&A: <問いの要旨>`、text は答えの markdown
- 新しい節を一番上 (進み具合の木の上) に置き、前の問いの節は `collapsed: true` にする。新しい mod (`済んだもの: True`) なら書いた時点で
  畳まれる (ユーザーが手で開けた節は開いたまま)。古い mod では collapsed は panel を開いたときと version を替えたときしか効かない
  (「書き方」) ので、もう出ている前の問いの節は、ユーザーが畳むまで開いたまま出る
- 問いの節が並ぶ順は新しいものが上。印の付いた節は、ほかの節と同じく次に書くときに外す
- mod が qa を知るようになったら (1 行が `qa: True` と出たら)、次に問いに答えるときに qa の節を作る。前の問いの markdown の節は
  そのまま残す (× で消せる)。項目に移さない

```json
{ "type": "markdown", "id": "qa-1123-1042", "title": "Q&A: 子 B の PR はもう merge できる?", "text": "- **まだ**\n  - CI が走っている", "collapsed": false }
```

### 端末の 1 行

- 答えたら、端末の返答は「panel の Q&A に答えた: <問いの要旨>」の 1 行だけにする (要旨は項目の `q` と同じ字)。答えの本文を端末に
  書かない
- 調べている間は「panel の Q&A で調べている: <問いの要旨>」
- panel が使えないとき (mod の無いハブ・panel のペインを開けなかった・Windows で pwsh が 5.1 しか無い) は、今までどおり端末に答えを書く

## チケット・進み具合・PR

panel のまとめの一番上 (Q&A の節があればその下) に、進み具合の木の節 (`work`。title は「チケット・進み具合・PR」) をいつも 1 つ置く。根に
この会話 (ハブ) の行を置き、その `children` に子の行を、子の行の下に子の進み具合の段 (`steps`) と、PR・成果物の行を入れ子にする
(チケットがあれば、ハブと子の行はチケットの行にする。ユーザーの指示 2026-11-19:
チケットの下にその進み具合を書き、この節を panel の一番上に置く。PR はたいていチケットに結ばれる。2026-11-18 の指示 (チケットと PR を
埋め込みのリンクつきで並べる節を標準で置く) で置いた一覧と、子の進み具合を、この 1 つの節にまとめた)。Dev Tracker のチケットのあるハブで、行をチケットの行にする手 (チケットの ID・URL・Status を
引いて書く・Status を進める) は、足し分の skill `pjp-hc-hub-private` (skill の一覧にあれば) の手。ユーザーが × で外した後は、新しい行が来るまで
置かない (「節を消す印 (×)」の「行を貯める節に × が付いたら」)。配った mod がこの節を知らなければ (「当てる順と、古い mod の
とき」)、下の「`work` を知らない mod のとき (3 つの節)」で書く。

- panel は書いた行をそのまま出す (panel から gh も Notion も引かない)。ID か題を押すと url を開き、状態は色つきの札で出る。札の色・
  字下げと線・畳める行を包む入れ子の箱 (深いほど地が前景の色に寄る)・畳み方・知らない値の出し方は `main.js` の頭のコメント
- 節は type で探す (× の後に置き直すと、id が `work-2` などになる)。同じ type の節は 1 つだけ置く。title は `チケット・進み具合・PR`。
  雛形は `@SKILL_DIR@/assets/panel/sections.json` の `work` の節 (ハブ・子・PR・成果物の行と、ユーザーの番の段の answer。チケットの行の形で書いて
  あるので、チケットが無ければ下の「行の種類」のとおりに直す)
- 置く場所はまとめの一番上 (「いま」より上。Q&A の節 `qa` があればその下 (ユーザーの指示 2026-11-23)。`panel-figures.md` の「雛形」の節の並び)。行が無くても置く (「(行はありません)」と出る)
- 行の種類: ハブと子の行は `kind` を書かない (mod はチケットの行として出す)。チケットが無ければ、子の行の `id` は子の英字 (`E`)、
  ハブの行は `id` を書かず、どちらも `url` を書かない (空の字も書かない)。`status` は、チケットの無い子の行では済んだときだけ書く
  (下の「行を足す・状態を進める」)。チケットがあれば `id` をチケットの ID にし、`url`・`status` を足す (足し分の手。子がチケットを
  切る前はチケットの無い行のまま)。外部タスク管理アイテム (GitHub Issue・GitLab Issue・Jira・Linear・Backlog・Notion 別 DB 等) は `kind` を `"task"` (別名 `"issue"` も可)、PR の行は `"pr"`、チケットの無い成果物の行は `"item"` にする
- 根の行は、ハブの行を先頭に、`related` の行 (子のものでない PR・関連のチケット) を最後に。`children` は、動いて
  いるもの (済んでいない子・open か draft の PR・段の残る成果物) を上に、済んだものをその下に、それぞれ足した順に並べる
- 済んだ行 (merge した PR・済んだ子・全段 done の成果物・完了した外部タスク) も消さずに残す。下に動いているものが無く済んだ行 (`status` が Done か Canceled のチケット・`done: true` または完了語彙の `task`・
  `steps` が全部 done の item・`state` が merged か closed の PR) のうち、下に中身 (`steps`・`children`・`note`) がある行は、mod が
  初めから 1 行に畳み、下に PR があれば数を添える。その行は字を一回り小さく・色を薄く・余白を詰めて出し、開いても小さいまま。done の段 (label の字を
  残した小さな札) も、mod が同じく小さく出す (「済んだものを残す (小さく畳む)」。ユーザーの指示 2026-11-27)。ハブは済んだ行を外さず、状態
  (`status`・`state`・`done`・段の `state`) を進めるだけ。要らなくなればユーザーが × を付ける
- 閉じた行は、ハブが状態を戻しても (Done の子に続きの PR を足して動き出しても) 閉じたまま、頭に 🔔 が出る (「開け閉めの覚えと 🔔」)。
  ユーザーに見てほしい行は、端末の返答か「いま」の節で知らせる
- title は短く言い換えてよい (全角 20 字ほど。PR の元の題は url の先で読める)。`who` は子の英字と端末 (`子 E · <machine>/t13`。ハブの
  行は `ハブ`)、`note` は一言 (`merge を聞いている`・`前の会話`)
- merge を聞く問いの body にも、その PR を `[dotfiles#12](<PR の URL>)` のリンクで書く (問いのペインから開ける)

### 段 (steps)

- 段は子の行と成果物の行に付け、子の仕事の流れで並べる (例 PR → Windows で確かめ → merge → 当てる (Windows で pull と
  `dotfiles apply`) → 片付け。チケットのある子は頭に `チケット`)。ハブの行には付けない
- 段は子に頼んだ仕事に要るものだけを 4〜6 つ選ぶ (段 `Windows で確かめ`・`当てる` は、Windows に当てる直しのときだけ)。子を立てた
  ときに終わりまでの段を並べ、最初の段 (例 `PR`。チケットのある子は `チケット`) だけを `active`、ほかを `todo` にする
- 子の報告が来るたびに state を進める。state は意味で選ぶ: `done` = 済んだ・`active` = いま (ユーザーの答えを待つ段も)・
  `todo` = まだ・`blocked` = 止まった (失敗した・子が問いや確認の画面で止まっている)
- ユーザーの番の段 (ユーザーが手で確かめる段など) は、`active` にするときに `answer` も書く。ユーザーはその段を
  押して、済んだことをハブに送れる (下の「段の answer (押して送る)」)
- 段 `merge` には answer を書かない。merge を待つ間 `active` にすれば、mod が子の行の下の open の PR から answer を作り、ユーザーが押して
  merge を頼める (下の「merge の段」)
- ユーザーが選ぶもののある段 (dotfiles を当てる段 `当てる` など) は、`active` にするときに answer の代わりに `choices` を書く。ユーザーはその段を
  押して選択肢を選び、選んだものをハブに送れる (下の「段の選択肢 (選んで送る)」と「dotfiles を当てる段」)
- merge した子・片付けた子の段も消さずに残す (その日の流れが一目で分かる)

### 段の answer (押して送る)

ユーザーの番の段は、panel の上で押して、済んだことをハブに伝えられる (ユーザーの指示 2026-11-23: 解説動画を見るなど、ユーザーに
委ねた段は、ユーザーが panel のその段を押して済んだことを伝えられるようにする)。段 `{ label, state }` に `answer` (1 行の文字列) を書くと、mod はその段を押せる札にする。押す (①) と段の
下に「<answer> を送る?」と「送る」「やめる」が出て、「送る」(②) で問いの「送信」と同じ手 (`hc send` でハブの端末に貼って Enter
1 回。クリップボードは使わない) で answer が届く。送った後は、その段が無くなるか answer が無くなるまで、段の下に「送った」と出る。① だけで ② を押さなかった
段は印のファイルに残り、ハブが次に panel.json を書くときに拾う (「段を押した印 (panel.steps.json)」)。

answer を書く段と字:

- ユーザーが手で確かめる段 (`Windows で確かめ` など、実機での確かめ): ユーザーに確かめを頼むとき (その段を active にする)。answer は
  `<名札> <確かめること (短く)> -> 確かめた` (名札は、チケットが無ければ `子 <英字>`、チケットがあればチケットの ID)
  - answer は済んだときの 1 つだけ。うまくいかなかったときはユーザーが端末で言うので、その段を blocked にして answer を外し、子に直しを
    頼む (確かめの待ちの行と答えを待つ印は、済んだと言われたときと同じに外す。直しを待つ間は、ユーザーの番ではない)
  - 確かめを頼んでターンを終えるときは、ほかの問いと同じく `pjp mark asking` も打つ (SKILL.md の 1.)
- 解説動画の行の段 (`見る`) の answer は、解説動画を使うホストの足し分の skill `pjp-hc-hub-private` (skill の一覧にあれば) の手

answer の決まり:

- answer を書くのは work の節の段だけ (`work` を知らない mod の flow の段には書かない)
- answer は「何を -> どうした」の形の、それだけで読める 1 行にする (問いの answer と同じ決まり。改行を入れない)
- PowerShell の文字列に写して打つので、引用符 (`'` `"` と、PowerShell が引用符として読む `‘` `’` `‚` `‛` `“` `”` `„`)・`` ` ``・`$` を
  書かない
- answer は state が `active` の段にだけ書く。段が済んだ・ユーザーの番でなくなった (blocked や todo に戻した) ら、その書き込みで answer を
  外す
- 同じ answer を 2 つの段に書かない (押した印は、木の中の label と answer の同じ段に当てて拾う)。書いた answer は、見てもらうもの・確かめる
  ことが替わったときのほかは書き換えない (書き換えると、押した印がその段に当たらなくなる)
- 同じことをもう一度頼む (直した後に確かめ直すなど) ときは、`->` の前に ` 2 回目`・` 3 回目` (その段で頼んだ回数) を
  足して、前の answer と分ける (例 `子 F ハブの hook を Windows で 2 回目 -> 確かめた`)。panel のペインを閉じている間は panel が印を外さないので、
  前に押された印が残っていると、同じ answer の段に当たってしまう
- 返答の文にも、段を押して送れることを短く書く (例「確かめたら panel の段「Windows で確かめ」を押して送ってください (端末で「確かめた」と言ってもよい)」)。
  answer を知らない mod (「当てる順と、古い mod のとき」の 1 行が `段の answer: False`) では段を押せないので、端末で言ってもらう

届いたら (段から届いた answer・拾った押した印・端末で直に言われたこと、どれも同じに処理する。同じ段は 1 往復に 1 回だけ):

- 端末で直に言われたときと同じに扱う (次の段を進める。確かめを頼んで答えを待つ印 (`pjp mark asking`) を付けていれば、
  「答えが届いたら」の 5. のとおり `pjp mark answered` か `asking`)
- その往復で、その段を done にして answer を外して書く (「段を押した印 (panel.steps.json)」の「済にする」手。書かないと、段の
  下に「送った」が出たまま残る)。問いの答えと違い、問いのペインは開け閉めしない (段はまとめのペインにある)

#### merge の段

子の PR の merge は、段 `merge` を押して頼める (ユーザーの指示 2026-12-16: 段に merge があるとき、ボタンを押して「merge して」を頼めるように
する)。ハブは段 `merge` に answer を書かない。mod が answer を作る (`main.js` の頭のコメントの「merge の段」。古い mod では作らない。
「当てる順と、古い mod のとき」の `merge の段: False`)。

- mod が作るのは、label が `merge` (前後の空白を除き、大文字小文字を問わない) で state が `active` の段に、押せる answer が無いとき。answer は
  `<PR の id> -> merge して` (例 `dotfiles#12 -> merge して`)。PR の id は、その行と下 (深さを問わない `children`) の `kind` が `pr` で `state` が
  `open` の行の `id` で、2 本以上なら木の順に `・` で並べる (`dotfiles#12・dotfiles-private#3 -> merge して`)
- `draft` の PR は数えない (draft のままでは merge できない。ready にしてから頼む)。`id` の無い PR の行も数えない。数える PR が無い段
  (PR の行がまだ無い・全部 draft か merged) は押せないまま (merge を頼めるのは、木に open の PR を書いた後)
- ハブが answer を書いた merge の段は、その answer のまま押せる (mod は作らない)。PR ごとに分けて頼ませたいときなどに書く
- 返答の文にも、段を押して頼めることを短く書く (例「merge してよければ panel の段「merge」を押して送ってください (端末で「merge して」と
  言ってもよい)」)。ターンを終える前に `pjp mark asking '<PR の id> の merge'` を打つ (SKILL.md の 1.)
- 段の札が送るのは merge だけ。release の要る repo の PR でも、札の answer に release を混ぜない (merge の承認と release の承認を分ける)。
  release を聞くのは、下の「merge の後の release の問い」

問いのペインで聞くのと段の札の使い分け:

- 段の札 (既定): merge してよいかを聞くだけのとき。段 `merge` を `active` にし、PR の行 (`state` が `open`・`ci`) を書けば、問いを出さない
  (release の要る repo の PR は、merge の後に release の問いだけを出す。下の「merge の後の release の問い」)
- 問いのペイン: 段の札では答えられないことを聞くとき。merge するかのほかに選ぶもの (順番・どの PR だけ・差分を見てから) がある・CI が落ちた
  まま merge するかを聞く・PR が draft・merge する PR が木に無い (子のものでない PR)・mod が古い (`merge の段: False`)。問いの body に PR を
  リンクで書く (上の「チケット・進み具合・PR」)。問いを出している間も段は押せるので、同じ PR の merge を両方から受けてよい

届いたら (段から届いた `… -> merge して`・拾った押した印・端末で直に「merge して」と言われたこと、どれも同じ):

- ユーザーの merge の承認として受け、answer に並ぶ PR (どれも今 open の PR) を merge する (子の PR の merge を頼まれたときと同じ手。入口は
  pack `pjp-pack-hc`)。同じ PR の merge の問いを出していれば、その問いに
  答えたものとして「答えが届いたら」の 1.〜4. も当てる。答えを待つ印は「答えが届いたら」の 5. と同じに外す
- merge する前に PR の state と CI を引き直す (上の「行を足す・状態を進める」の PR の行の手)。merge できない (CI が落ちた・conflict・draft に
  戻った・もう閉じた) なら merge せず、わけを返答に書き、段を `blocked` にする (answer が無くなり、押した印も外れる)。直ったら `active` に戻す
- merge したら、PR の行の `state` を `merged` にし、段 `merge` を `done` にして次の段を `active` にする (「済にする」手には入れない)。
  merge の後は SKILL.md の「3. repo の中を変えるとき (集約)」(子の「merge の後にすること」と片付け)。release の要る repo の PR なら、
  下の「merge の後の release の問い」も

#### merge の後の release の問い

release の要る repo の PR は、merge するかと別に、merge の後に release まで行うかを毎回聞く (ユーザーの指示 2026-12-16: PR を merge する
問いと、merge の後に release まで行うかの問いを分ける。release は供給網と token にかかわるので、承認を混ぜない)。release の要る repo かの
見分けと release の進め方 (版を決める・CHANGELOG・tag・Release・token と供給網の確かめ) は skill `pjp-release` (agent-skills) に任せ、ここには
写さない (repo ごとの手順は、`pjp-release` が指す repo の文書)。

- 聞く時:
  - merge を問いのペインで聞くとき: merge の問いの次に、2 つ目の問い「merge の後に release まで行うか」を並べる (「書き方」の例の `release-12`)
  - merge を段の札で頼まれたとき (問いを出していない): merge した後に、release の問いを問いのペインに出す (段の札は merge だけを送る)
  - 端末で直に「merge して」と言われたときも、段の札と同じに merge の後に聞く。「release まで」と言われていれば、それを release の答えとして
    受け、問いを出さない
- 問いの形: `id` は `release-<番号>`、title は `<repo> #<番号> の merge の後に release まで行うか`、body に PR のリンク (`[dotfiles#12](<PR の URL>)`)。
  answer は `<PR の id> release -> する` と `<PR の id> release -> しない` (例 `dotfiles#12 release -> する`)。推すか (`recommended`) は
  `pjp-release` の見分け (repo の版を切る時機の決まり) で決め、決まらなければ付けない。ターンを終える前に `pjp mark asking` の要旨に release も入れる
- 同じ repo の PR を続けて merge するときは、PR ごとでなく repo ごとに 1 つ聞いてよい (answer は `<repo> release -> する`。最後の merge の後に聞く)
- 答えが届いたら (「答えが届いたら」の 1.〜5. を当てる):
  - `… release -> する`: merge が済んでいれば、`pjp-release` の手で release を進める。repo の中を変える (版上げの PR・tag の push) ので、ハブは
    自分でせず子に頼む (merge した PR の子に「merge の後にすること」と一緒に頼むか、子を立てる。SKILL.md の「3. repo の中を変えるとき (集約)」)。
    merge がまだ (`まだ merge しない` と並んで届いた・merge できなかった) なら、merge が済むまで持ち越し、merge の後に進める
  - `… release -> しない`: release せずに進める (次の版に溜める)
  - merge の承認だけが届き、release の答えが無いときは、release しない (merge の承認を release の承認として受けない)
- 進み具合の木には、release の要る repo の子に段 `release` (`merge` の後) を置いてよい。answer は書かない (問いのペインで聞く)。聞いている間は
  `active`、release したら `done`、しないと決まったら外す

#### 段の選択肢 (選んで送る)

ユーザーが選ぶもののある段には、answer の代わりに選択肢 `choices` を書く (ユーザーの指示 2026-12-16: dotfiles を当てる段では
`apply-all`・`apply-single`・`apply済み` の 3 つの選択肢を出す。作り方は、ハブが段に汎用の `choices` を書く形)。mod の振る舞いの正は `main.js` の
頭のコメントの「段の選択肢」(古い mod では押せない。「当てる順と、古い mod のとき」の `段の選択肢: False`)。

```json
{ "label": "当てる", "state": "active", "choices": [
  { "label": "apply-all", "answer": "/pjp-dotfiles-apply-all" },
  { "label": "apply-single", "answer": "/pjp-dotfiles-apply-single local" },
  { "label": "apply済み", "answer": "TKT-n dotfiles の反映 -> 当てた" } ] }
```

- 押すと: 段を押す (①) と段の下に箱が開き、選択肢のボタン (`choices` の並び) と「やめる」が並ぶ。ボタンを押す (②) と、確かめを挟まずに
  その answer を段の answer の「送る」と同じ手 (`hc send`) で送る。送れたら箱の代わりに「「<label>」を送った (<answer>)」と出る
- `label` はボタンの字 (短く。全角 10 字ほど)、`answer` は上の answer の決まりのとおり (それだけで読める 1 行。引用符・`` ` ``・`$` を書かない)。
  選択肢は 2〜4 つにし、推す方を先に並べる
- `choices` を書く段には `answer` を書かない (mod は `choices` を先に見て `answer` を捨てる。両方を書くと、`choices` を知らない古い mod でだけ
  `answer` が効いて紛れる)。`merge` の段に書くと、mod は merge の answer を作らない
- `choices` も answer と同じく `active` の段にだけ書き、段が済んだ・ユーザーの番でなくなったら、その書き込みで外す。同じ answer を 2 つの段の
  `choices` に書いてよいのは、その answer が届けば両方の段が済む (同じことを指す) ときだけ (2 人の子の `当てる` の段の
  `/pjp-dotfiles-apply-all` など)。選択肢の段の押した印は拾わない (下の「段を押した印 (panel.steps.json)」) ので、印の取り違えは起きない
- `/` で始まる answer は、`<hc from=…>` の札が付かずにユーザーの発言と同じに届き、Claude Code がユーザーの打った slash command として流す
  (ユーザーが打ったのと同じなので、`disable-model-invocation` の skill (`pjp-dotfiles-apply-all`・`pjp-dotfiles-apply-single`) も動く)。札が付いて
  届いた (`<hc from=…>/pjp-…</hc>` の形。herdr-app を hc の端末の中から起こしたときなど) ときと、command として流れずに字のまま届いたときは、
  ハブはその skill を自分では流さない (明示呼び出し専用の skill は、ユーザーが打ったときだけ動かす)。返答に「panel から送った `/…` が
  command として効かなかったので、端末で `/…` と打ってください」と書き、段は `active` のまま (`choices` を残す)
- 届いたら (段から届いた answer・端末で直に打たれた・言われたこと、どれも同じ): answer の字で、今の panel.json の `choices` にその answer がある
  段を引き、その段ごとの決まり (下の「dotfiles を当てる段」など) で処理する。済んだ段は「段を押した印 (panel.steps.json)」の「済にする」手で
  done にして `choices` を外す (answer の段と同じ手)。返答の文にも、段を押して選べることを短く書く (例「当てるなら panel の段「当てる」を押して、
  apply-all・apply-single・apply済み から選んでください (端末で打ってもよい)」)

#### dotfiles を当てる段

段 `当てる` (dotfiles の変更を merge した後に、ユーザーがマシンへ `dotfiles apply` (Linux・WSL・macOS は setup) で反映する段) を `active` に
するとき (子の PR を merge した後) は、`choices` に次の 3 つをこの順で書く (`段の選択肢: False` の mod では、`apply済み` の answer だけを書く)。

| label | answer |
| --- | --- |
| `apply-all` | `/pjp-dotfiles-apply-all` |
| `apply-single` | `/pjp-dotfiles-apply-single <マシン>` |
| `apply済み` | `<名札> dotfiles の反映 -> 当てた` |

- `<マシン>` は、子の直しを当てるマシンの `pjp-dotfiles-apply-single` の引数 (`hc machine ls` の名前か、ハブのいるこの PC を指す `local`)。
  Windows の直し (`win/`・PowerShell・herdr-app の mod・Windows の runner・Windows に配る skill など) は `local`。Linux・WSL・macOS だけの
  直しは、そのマシンの `hc machine ls` の名前 (1 台に決まるときだけ)。1 台に決まらない (Windows と Linux の両方に効く・どのマシンか
  分からない) ときは引数を付けずに `/pjp-dotfiles-apply-single` と書く (skill がマシンを選択肢で聞く)
- `<名札>` は段の answer と同じ (チケットの ID。チケットが無ければ `子 <英字>`)
- 届いたら:
  - `/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single …`: その skill がこの会話で流れる (ユーザーが打ったのと同じ。流れている間、段は
    `active` のまま)。流れ終えたら、skill の報告の表で、子の直しを当てるマシンの行が OK なら、その answer を `choices` に持つ段を done に
    して `choices` を外す (「済にする」手にその answer を渡す。apply-all が当てるマシンの OK な子の段を全部済ませる)。当てるマシンが
    失敗した・飛ばした (接続していない) なら、その段を `blocked` にして `choices` を外し、わけを返答に書く (「済にする」手は同じ answer の段を
    全部済ませるので、`blocked` にする段を先に直してから流す)。直したら `active` に戻して `choices` を書き直す
  - `<名札> dotfiles の反映 -> 当てた`: ユーザーが自分で当てた。段を done にして `choices` を外し、次の段 (`Windows で確かめ` など) へ進める

### 行を足す・状態を進める

| 起きたこと | 書くもの |
| --- | --- |
| panel を初めて書く (会話の始め・開き直しで前の panel.json が消えていたとき) | 節を一番上 (Q&A の節があればその下) に置き、根にこの会話の行 (`title` は会話の主題・`who` は `ハブ`) を置く。子がいれば子の行も |
| 子を立てた | ハブの行の `children` に、`id` (子の英字)・`title` (頼んだことの一言)・`who`・`steps` (最初の段が `active`) の行を足す |
| 子が PR を出した | 子の行の `children` に PR の行を足す (出した直後は、ふつう `state` が `open` か `draft`、`ci` が `pending`)。段を進める |
| CI の結果が分かった (子の報告・merge を聞く前) | PR の行の `ci` を `pass` か `fail` にする |
| 子の PR の merge を待つ (merge してよいかをユーザーに委ねる) | 段 `merge` を `active` にする (answer は書かない。「段の answer (押して送る)」の「merge の段」) |
| release の要る repo の PR の merge を聞く・merge した | release の問いを並べる・出す (「merge の後の release の問い」)。段 `release` があれば `active` |
| merge した・merge せずに閉じた | PR の行の `state` を `merged` か `closed` にし、段を進める |
| dotfiles の変更を merge し、当てる段になった | 段 `当てる` を `active` にし、`choices` に apply-all・apply-single・apply済み を書く (「段の answer (押して送る)」の「dotfiles を当てる段」) |
| 子の報告で段が進んだ・子が止まった | 段の `state` を進める (止まったら `blocked`。answer か `choices` のある段なら、それも外す) |
| 子が済んだ (PR が merge され、merge の後にすることも済んで片付けた・PR を出さずにやめた) | チケットの無い子の行の `status` を `Done` (やめたなら `Canceled`) にする。mod が済んだ行として小さく畳む |
| 子が PR の無い成果物を作り始めた (作る子を立てた・子が知らせてきた) | 成果物のもとの行 (説明する PR の子の行。2 つ以上の子にまたがればハブの行) の `children` に、`item` の行 (`title` は成果物の名前・`who`・`steps`) を足す |
| ユーザーに手で確かめてもらう段になった (実機での確かめ) | その段を active にし、answer を書く (「段の answer (押して送る)」) |
| 段の answer が届いた・送られていない押した印を拾った・ユーザーの番の段が済んだと端末で直に言われた | その段を done にして answer を外し、次の段を進める (処理は同じ所の「届いたら」) |
| ユーザーの番の段がうまくいかなかったと言われた (確かめで直すものが見つかった) | その段を blocked にして answer を外す。直った後に確かめ直すときは active に戻し、` 2 回目` を足した answer を書く |
| 子のものでない PR・関連のチケット・外部タスクを見せる (merge を聞くほかの PR・前の会話のもの・対応する GitHub Issue 等) | 根の最後に `related: true` の行を足す (`note` にわけを一言)。該当する子・チケットに紐づく外部タスクはその `children` に `kind: "task"` で足す |

### 外部タスク管理アイテム (`kind: "task"`)

GitHub Issue・GitLab Issue・Jira・Linear・Backlog・Notion の別 DB・Asana など、Dev Tracker 以外の媒体で管理されているタスクが会話や子の報告に出てきたら、ユーザーに言われなくても自律的に `work` の木へ `kind: "task"` (別名 `"issue"`) として載せる。欄の意味と色マップの正は `main.js` の頭のコメントの `// 外部タスク (kind "task"):`。

- 載せる基準 (自律掲載):
  - この会話で取り組む・対応する外部 Issue や別媒体のチケット (例: 修正対象の GitHub Issue、顧客・案件管理の Jira / Linear / Backlog チケット、調査元の Notion DB ページ) は、該当するハブ/子の行の `children` か、`related: true` の根の行に足す
  - 単なる背景知識・参考リンクとして一瞬触れただけの他者 OSS の Issue までは無理に載せない (必要なら「いま」や `memo` に置く)
  - `pjp mark hook` は外部 Issue URL の漏れでターンを止めないため、会話・子の報告を見てハブ自身が過不足なく更新する
- 主な欄:
  - `kind`: `"task"` (`"issue"` も同じ扱い)
  - `source`: 媒体の名札 (例 `"GitHub Issue"`・`"GitLab Issue"`・`"Jira"`・`"Linear"`・`"Backlog"`・`"Notion"`)。ID の左に枠チップで出る
  - `id`: 外部タスクの ID (例 `"dotfiles#412"`・`"PROJ-123"`)。右に ID コピーボタンが付く
  - `title`・`url`: 短い題と http/https の URL
  - `status` (または `state`): 元の媒体のステータス文字列そのまま (英語の一般語彙は自動で色分け、日本語や独自ステータスは `muted` チップでそのまま表示)
  - `done` (任意 boolean): 独自ステータスで自動判定とずれるときだけ `true` / `false` で済んだ行扱いを明示上書きする
- 例:

```json
{
  "kind": "task",
  "source": "GitHub Issue",
  "id": "demo-repo#42",
  "title": "外部課題の対応",
  "url": "https://github.com/example/demo-repo/issues/42",
  "status": "open"
}
```

- 外部タスクを知らない古い mod (「当てる順と、古い mod のとき」の 1 行が `外部タスク: False`) では、`kind: "item"` (または Dev Tracker 語彙に合う状態なら `ticket` 行) で書き、`title` か `note` に `[GitHub Issue] open` のように媒体と状態を添える

チケットのあるハブで、子のチケットの ID が分かったとき・チケットの Status が変わったときに行を直す手と、解説動画の行の手は、足し分の
skill `pjp-hc-hub-private` (skill の一覧にあれば) の手。

- 値は元の言葉のまま写す: `state` は `open`・`draft`・`merged`・`closed`、`ci` は `pass`・`fail`・`pending` (CI の無い PR は空の字 `""`)。
  チケットの無い子の行の `status` は、済んだときの `Done`・`Canceled` だけ
- 状態と URL は覚えで書かず、次の手で引いてから書く。PR の URL は `https://github.com/<owner>/<repo>/pull/<番号>` (gh が出す
  `url`)

```powershell
# PR の行 (埋めるもの: <owner>/<repo> (例 pollenjp/dotfiles)・<repo>・<番号>・<短い題>・<一言>)
# <短い題> は $p.title (PR の題) を全角 20 字ほどに縮めたもの。言うことが無ければ note の項を消す
$p = gh pr view <番号> --repo <owner>/<repo> --json url,state,isDraft,title | ConvertFrom-Json
$b = @(gh pr checks <番号> --repo <owner>/<repo> --json bucket 2>$null | ConvertFrom-Json | ForEach-Object { $_.bucket })
$ci = if ($b -contains 'fail' -or $b -contains 'cancel') { 'fail' } elseif ($b -contains 'pending') { 'pending' } elseif ($b -contains 'pass') { 'pass' } else { '' }
# draft は開いている間だけ (閉じた draft の PR も isDraft は true のまま)
[ordered]@{ kind = 'pr'; id = '<repo>#<番号>'; title = '<短い題>'; url = $p.url; state = $(if ($p.state -eq 'OPEN' -and $p.isDraft) { 'draft' } else { "$($p.state)".ToLower() }); ci = $ci; note = '<一言>' } | ConvertTo-Json -Compress
```

- 出た 1 行の JSON を、表の足す所 (根の `rows` か、上の行の `children`) に足す。状態を進めるときは、同じ id の行 (id の無い行は
  同じ `who` の行) の欄だけを書き換え、`steps` と `children` は残す。進める行が節に無ければ × で外した行なので、足さない。足す行の
  上の行が節に無いとき (× の後) は、「行を貯める節に × が付いたら」のとおり根に置く
- 開き直しで前の panel.json を写したときは、進み具合の木も写したままにする (× で外した木を置き直さない)
- CI の無い PR (dotfiles-private など) では `gh pr checks` が何も出さず (「no checks reported」は stderr へ出る)、`ci` は空の字になる

### 木の漏れの hook (`pjp mark hook prompt|stop`)

子を立てた・子が PR を出した後に木を直すのを、人の注意に頼らないための hook (ユーザーの指示 2026-12-04: panel に出ない事態を
避ける hook)。ハブの雛形の答え待ちの印の hook (SKILL.md の 1.) と同じコマンドが、続けてこの照らし合わせもする (雛形の
登録は替えていないので、道具を新しくすれば作り済みの worktree でも効く)。panel.json は、まとめを開いたときに `pjp hub panel open`
(か「端末を割って開く」の script) が付ける label `pjp.panel` から引く。label が無い・panel.json が無い会話 (panel を開いていない
ハブ・子・ハブの外) では何もしない (panel を開いていない会話に開かせるのは「開いていない会話の hook」)。panel.json を JSON として
読めないときは木を比べず、下の表の欄の検査がそのことを知らせる。gh も Notion も引かず、手元の
控えと panel.json だけを比べる。

| hook | 比べるもの | 漏れていたら |
| --- | --- | --- |
| 子の報告 (`<hc from=…>`) が届いたとき (`prompt`) | 報告の文の GitHub の PR の URL | 文脈に「… から届いた報告の PR が panel (…) の進み具合の木に無い: <repo>#<番号> (<URL>)」と差し込む (止めない)。URL は控え (子の控え `<親のチケット>.tsv` の隣の `<親のチケット>.panel.json`) にも残す |
| ターンの終わり (`stop`) | 立っている子 (`pjp child ls` の子。片付けた子は見ない) の英字と、子の端末の label `pjp.ticket` のチケット、控えた PR (片付けた子の PR は見ない) | 「panel (…) の進み具合の木 (work の節) に無い: 子 F (TKT-n)・dotfiles#393 (子 F)」の文脈でターンを 1 回続けさせる。同じ漏れでは 2 回目から止めない |
| ターンの終わり (`stop`) | panel.json の欄 (`pjp hub panel check` と同じ検査。JSON として読めるかも) | 「panel (…) の欄が決まり … と合わない」と、誤り・警告の行 (10 行まで) の文脈でターンを 1 回続けさせる。同じ行では 2 回目から止めない。直して `pjp hub panel push` で確かめて出す (上の「panel.json を壊さない」) |

- 木にあるとみなすのは、行を持つ節 (`work`・`work` を知らない mod の `flow`・`prs`・`tickets`) の中: 子は行の `id` が英字かチケットの
  ID か、どこかの字に `子 <英字>` (`who` の `子 F · …`)、チケットは行の `id` か字のどこかにその ID、PR は字のどこかに URL か
  `<repo>#<番号>`。「いま」などの文の節に書いただけでは足りない
- 子の行はあっても、子のチケットの ID が木に無ければ「子 F のチケット TKT-n」と出る (チケットを切る前に足した英字の行のまま。
  チケットの行に直す手は、足し分の skill `pjp-hc-hub-private` (skill の一覧にあれば))
- 止められたら: ふだんの手 (上の「行を足す・状態を進める」) で、出た子・チケット・PR の行を足して panel.json を書き直す (書く前に
  段を押した印と消す印を読むのも同じ。PR の状態は gh で引く)。ユーザーが × で外した節・行のもの、子の報告に書かれただけで
  その子の PR でないものは足さずに、そのままターンを終えてよい (同じ漏れでは、もう続けさせない)
- 答え待ちの印の後始末 (`pjp mark answered` か `asking`) と同じターンの終わりに重なると、2 つの文脈が 1 つにまとまって届く。
  続けさせた回 (`stop_hook_active`) には比べない
- 漏れた子と PR は、正本を出す道具 (`pjp hub panel push`・hook の出し直し) も、写しと cc-pages の木にだけ足す (`木に足した: …` の行。
  段も merge の札も無い行なので、この hook の知らせのとおり正本に書く。正本の木に一度出した行は、外しても道具は足し直さない)
- この hook の前に開いた panel (label `pjp.panel` の無い会話。`pjp mark show` の `pjp.panel: -`) は、`pjp mark panel '<panel.json の
  絶対パス>'` を 1 回打てば効く (開き直さなくてよい。panel.json が `<scratchpad>\hub-panel\panel.json` なら、`pjp hub panel open` も開かずに
  label だけを付ける)。開き直して panel.json の置き場所が替わったときは、道具 (か script) が付け直す
- 済んだ PR の段が `active` のまま残っているか (merge したのに段が進んでいない) は見ない

### `work` を知らない mod のとき (3 つの節)

配った mod が進み具合の木の節を知らない間は (「当てる順と、古い mod のとき」)、`work` の節を置かず、同じ中身を前の 3 つの節に
分けて書く (一覧の節を知る dotfiles #256 の後の mod の書き方。それより前の mod は、同じ所のとおり PR とチケットを markdown の節に
書く)。いつ行を足し、状態を進めるかは上の表と同じ (チケットのあるハブでは、子のチケットの ID が分かったら `tickets` に行を足す)。値は上の
手で引き、`kind` と `who` を外して、子の英字を `note` に入れる。

| 節 (type と id・title) | 行にするもの | 行の欄 |
| --- | --- | --- |
| `flow` (`kids`・子の進み具合) | 段を持つ行 (子・成果物) | `label` (`子 E <一言>`)・`sub` (PR。チケットがあればチケットも: `TKT-m · dotfiles #12`)・`steps` |
| `prs` (`prs`・PR) | PR の行 (`related` のものも) | `id` (`<repo>#<番号>`)・`title`・`url`・`state`・`ci`・`note` (`子 E · TKT-m。merge を聞いている`) |
| `tickets` (`tickets`・チケット。チケットのあるハブだけ) | チケットの行 (ハブ・子・`related`。id の無い行は除く) | `id`・`title`・`url`・`status`・`note` (`ハブ`・`子 E`・`関連。前の会話`) |

- 並び: 「図に描けないこと」の後ろ (前の話の前) に `flow` → `prs` → `tickets` (`panel-figures.md` の「雛形」の節の並び)。`prs` は開いている
  もの (open・draft) を上に、merge・close したものをその下に、それぞれ新しい順。`tickets` はハブのチケットを先頭に、子の
  チケットを閉じていないもの・閉じたもの (Done・Canceled) の順に
- `prs` (チケットのあるハブでは `tickets` も) は panel を初めて書くときから (行が無くても) 置き、`flow` は最初の子を立てたときから置く。状態を進めるときは、
  rows にある同じ行 (`flow` は同じ子の行、`prs`・`tickets` は同じ id の行) を書き換える

例 (前の書き方。進み具合の木と同じ中身を 3 つの節に分けたもの):

```json
{
  "version": 1,
  "title": "ハブ: panel の × を直す",
  "updated": "11/17 15:20",
  "sections": [
    { "type": "markdown", "id": "now", "title": "いま", "text": "- **待っていること**\n  - 子 E の **#12** の merge" },
    {
      "type": "flow", "id": "kids", "title": "子の進み具合",
      "rows": [
        {
          "label": "子 E panel の mod を直す", "sub": "dotfiles #12",
          "steps": [
            { "label": "PR", "state": "done" },
            { "label": "merge", "state": "active" },
            { "label": "当てる", "state": "todo" }
          ]
        }
      ]
    },
    {
      "type": "prs", "id": "prs", "title": "PR",
      "rows": [
        { "id": "dotfiles#12", "title": "panel の mod を直す", "url": "https://github.com/pollenjp/dotfiles/pull/12", "state": "open", "ci": "pass", "note": "子 E。merge を聞いている" }
      ]
    }
  ]
}
```

### `work` を知る mod に切り替わったら

`work` を知らない mod の 3 つの節で書いてきた会話で、「当てる順と、古い mod のとき」の 1 行が True と出たら、その書き込みで
`work` の節に切り替える:

1. 消す印を読み、印の節を外す (「節を消す印 (×)」)
2. 残った節 (`flow`・`prs`。チケットのあるハブでは `tickets` も) の行から `work` の節を作る:
   - チケットのあるハブでは、`tickets` のハブの行を根に、子の行をその `children` に、関連の行を `related` の根の行にする。`note` の `ハブ`・子の英字は
     `who` へ移し (子の端末は `pjp child ls` で引いて足す。片付けた子で引けなければ英字だけ)、関連の行の頭の `関連。` は落として、
     残りの一言だけを `note` に残す
   - `prs` の行は `kind` を `"pr"` にして、その PR を出した子の行の `children` へ移す。`note` の頭の子の英字 (とチケット。
     `子 E · TKT-m。`) は木の位置で分かるので落とし、残りの一言だけを残す。子のものでない PR は `related` の根の行にする
   - `note` に何も残らない行は、`note` の項を消す
   - `flow` の行の段は、その子のチケットの行の `steps` へ移す。チケットの行の無い `flow` の行 (チケットの無いハブでは全部) は、
     `label` の子の英字を `id` と `who` に、一言を `title` にした、`steps` を持つ行にし、根に置いたこの会話の行 (`title` は会話の主題・
     `who` は `ハブ`) の `children` に入れる
   - × で外されて無い節の行は戻さない。上の行にできる行が無ければ、残った行を根に置く。節が全部無ければ `work` も
     置かず、新しい行が来たときにその行だけで置く (「行を貯める節に × が付いたら」)
3. `work` の節を一番上 (Q&A の節があればその下) に置き、前の節を外す

## メモ (会話中のふとした情報)

会話の中でふと出てきた「説明 + 値」の情報 (例:「〇〇は `C:\xxx\yyy.jpg` に保存しました」・確認用 URL・よく使うコマンド・一時的な ID 等) を、Q&A とは別の独立した節 `memo` (`type: "memo"`) に 1 件 = 1 単位として残す。欄の意味と安全なローカルパス起動の正は、配った `main.js` の頭のコメントの `// メモ (type "memo"):`。

### 置き場所・項目の欄・自律記録基準

- 置き場所: 進み具合の木 `work` のすぐ下 (`Q&A` → `チケット・進み具合・PR` → `メモ` → `いま` → 図 → `図に描けないこと` → `前の話`)。初めの id は `memo`、title は `メモ`。メモが 0 件の会話では `memo` の節自体を置かない
- 新しい項目を `items` の先頭に足す。節の見出しには表示中の件数 `(N)` が自動で付く
- 項目の欄:
  - `id`: `memo-<MMdd-HHmm>` (同じ分に 2 つ目なら `-2`、`-3`)。節の id・Q&A の項目の id と重ねない。書き換えても変えない
  - `label`: 何の情報か (素の字。例: `スクリーンショットの保存先`)
  - `value` (任意): ファイルパス・URL・コマンド・ID 等。空ならコピーボタンは `label` を写す
  - `kind` (任意): `"path"` | `"url"` | `"text"`。省略時は `value` から自動判定 (`http/https` URL → `"url"`、panel を出すマシンの形のパス (Windows はドライブ/UNC パス、Linux は `/` で始まる絶対パス) → `"path"`、それ以外 → `"text"`)
  - `at` (任意): `MM/dd HH:mm` (JST。PowerShell 書式は `MM\/dd HH:mm`)
  - `detail` (任意 markdown): 補足説明。中身がある項目だけ `▸`/`▾` で開閉でき、既定は閉じる (`open: false`)
- ボタン: すべての項目にコピー (`copy.svg`)・個別 `×` が付く。`url` には「開く」(ブラウザ)、`path` には「フォルダ」(エクスプローラー・Linux はファイルマネージャーで場所を開く) と、安全なデータ拡張子またはディレクトリ候補のときだけ「開く」(既定アプリ。`.exe`・`.ps1`・`.bat`・`.lnk`・`.sh`・`.desktop` 等の実行系には出ない) が付く。マシンの形でないパス (Linux の panel の Windows のパス) はコピーだけ
- 自律記録基準:
  - 記録するもの: ユーザーや子が保存した画像・PDF・ログ等のローカルパス、後で開くダッシュボードや参考 URL、この会話で繰り返し使うコマンドや一時 ID・出力先
  - 記録しないもの: **シークレット (API キー・パスワード・token・秘密鍵・Cookie 等) は絶対に載せない** (`pjp-secrets`)。すでに `work` の木にあるチケット/PR/外部タスクや、Q&A で回答済みの長文解説を重複して載せない

最小の例 (panel.json の `sections`、`work` のすぐ下):

```json
{
  "type": "memo",
  "id": "memo",
  "title": "メモ",
  "items": [
    {
      "id": "memo-1217-1530",
      "label": "スクリーンショットの保存先",
      "value": "C:\\Users\\example\\Pictures\\capture.jpg",
      "kind": "path",
      "at": "12/17 15:30",
      "detail": "- **用途**\n  - 確認用に保存した画像",
      "open": false
    },
    {
      "id": "memo-1217-1525",
      "label": "確認用ダッシュボード URL",
      "value": "https://example.com/dashboard",
      "at": "12/17 15:25"
    }
  ]
}
```

### 項目を足す (PowerShell の雛形)

消す印を読んで節と項目 (`qa`・`memo`) を外し、`memo` の節を `work` のすぐ下 (無ければ `qa` の下・先頭) に置いて新しい項目を頭に足し、書く前に `System.Text.Json` で読み、書いた後に `pjp hub panel push` で確かめて出す (項目の欄は `id`・`label`・`value`・`kind`・`at`・`detail`・`open` だけ。`text` などほかの欄に書いた中身は出ない)。

```powershell
# 埋めるもの: <この会話の scratchpad の絶対パス>・<新しい節の id (通常 memo、×後は memo-2 等)>・<label>・<value (無ければ '')>・<detail (無ければ '')>
$sp = '<この会話の scratchpad の絶対パス>'
$file = Join-Path $sp 'hub-panel\panel.json'
$label = '<何の情報か>'
$value = '<パスや URL や値 (空なら空文字)>'
$detail = ''
$marks = $null; if ((pjp hub --help | Out-String).Contains('pjp hub panel marks')) { $marks = pjp hub panel marks --scratchpad $sp | Out-String | ConvertFrom-Json }
$ids = @(); if ($marks) { $ids = @($marks.dismissed | ForEach-Object { $_.id }) }
else { $dismiss = $file -replace '\.json$', '.dismiss.json'; if (Test-Path $dismiss) { $ids = @((Get-Content -Raw $dismiss | ConvertFrom-Json).dismissed | ForEach-Object { $_.id }) } }
"印: $($ids -join ', ')"
$panel = Get-Content -Raw $file | ConvertFrom-Json
$panel.sections = @($panel.sections | Where-Object { -not $_.id -or $_.id -cnotin $ids })
foreach ($s in $panel.sections) {
    if (($s.type -eq 'qa' -or $s.type -eq 'memo') -and $null -ne $s.items) { $s.items = @($s.items | Where-Object { -not $_.id -or $_.id -cnotin $ids }) }
}
$memo = @($panel.sections | Where-Object { $_.type -eq 'memo' })[0]
if (-not $memo) { $memo = [pscustomobject][ordered]@{ type = 'memo'; id = '<新しい節の id>'; title = 'メモ'; items = @() } }
if ($null -eq $memo.items) { $memo | Add-Member -NotePropertyName items -NotePropertyValue @() -Force }
$now = Get-Date
$base = 'memo-' + $now.ToString('MMdd-HHmm')
$used = @($memo.items | ForEach-Object { $_.id }) + $ids
$id = $base; $n = 2; while ($id -cin $used) { $id = "$base-$n"; $n++ }
$itemHash = [ordered]@{ id = $id; label = $label; at = $now.ToString('MM\/dd HH:mm') }
if ($value.Trim() -ne '') { $itemHash.value = $value.Trim() }
if ($detail.Trim() -ne '') { $itemHash.detail = $detail.Trim(); $itemHash.open = $false }
$memo.items = @([pscustomobject]$itemHash) + @($memo.items)
# work のすぐ下 (work が無ければ qa の下、どちらも無ければ先頭) に配置する
$rest = @($panel.sections | Where-Object { $_.type -ne 'memo' })
$placed = [System.Collections.Generic.List[object]]::new()
$inserted = $false
$anchor = if (@($rest | Where-Object { $_.type -eq 'work' }).Count -gt 0) { 'work' } elseif (@($rest | Where-Object { $_.type -eq 'qa' }).Count -gt 0) { 'qa' } else { $null }
if (-not $anchor) { $placed.Add($memo); $inserted = $true }
foreach ($s in $rest) {
    $placed.Add($s)
    if (-not $inserted -and $s.type -eq $anchor) { $placed.Add($memo); $inserted = $true }
}
if (-not $inserted) { $placed.Add($memo) }
$panel.sections = @($placed)
$panel.updated = $now.ToString('MM\/dd HH:mm')
$json = $panel | ConvertTo-Json -Depth 20
[System.Text.Json.JsonDocument]::Parse($json).Dispose()
Set-Content -LiteralPath $file -Value $json -Encoding utf8NoBOM
# 書いた後に確かめて出す (「panel.json を壊さない」)
$help = pjp hub --help | Out-String
if ($help.Contains('pjp hub panel push')) { pjp hub panel push --scratchpad $sp | Out-String; if ($LASTEXITCODE -ne 0) { throw "panel.json の欄に誤りか、出せない所がある (上の行を直す)" } }
elseif ($help.Contains('pjp hub panel check')) { pjp hub panel check $file | Out-String; if ($LASTEXITCODE -ne 0) { throw "panel.json の欄に誤り (上の行を直す)" } }
else { [System.Text.Json.JsonDocument]::Parse((Get-Content -Raw -LiteralPath $file)).Dispose() }
"足した: $id"
```

### 消す印

- 項目の × の印は `panel.dismiss.json` の `dismissed` に項目の `id` (`section` に節の `id`) で書かれる。次に panel.json を書くときに `items` から外し、外した `id` は使い直さない
- `memo` 節そのものに × が付いたら節ごと外し、次に新しいメモを足すときに新しい id (`memo-2`・`memo-3` 等) で作り直す (外した項目は戻さない)

### `memo` を知らない mod のとき

配った mod の頭のコメントに `// メモ (type "memo"):` が無い (「当てる順と、古い mod のとき」の 1 行が `memo: False`) 間は、`work` のすぐ下に `markdown` の節 (`id: "memo"`, `title: "メモ"`) として箇条書き (`- **<label>**\n  - \`<value>\``) で書く。`memo: True` になったら次の書き込みから `type: "memo"` に切り替える。

## 図

何を図にするか・1 枚の形・色・動きの置き方・雛形 (`@SKILL_DIR@/assets/panel/` の SVG と、panel.json の節の `sections.json`) は
`panel-figures.md`。ここは書く手の決まり。

- SVG を正本の隣の `fig\` に先に書き、その後で正本に載せて (src は `fig/<名前>.svg`) 出す (`pjp hub panel push`)
- 同じ名前で描き直してよい (道具が中身から写す名前を作るので、herdr-app も描き直す。前の形の図 (herdr-app の home に置いた図) は、
  同じ名前で書き換えても描き直らなかった)
- panel は図をペインの幅に合わせて縮め・大きくし (0.1〜2 倍)、ユーザーが図をクリックすると、図だけを大きく出す小窓 (marks も動く)
  で開く。小窓があっても、まとめのペインのままで読める大きさに描く (`panel-figures.md` の「大きさと字」)
- panel.json の width・height は表に出る大きさで、SVG の viewBox の幅・高さと同じにする。SVG の根の width・height はその 4 倍にする
  (`panel-figures.md` の「細かさ」。herdr-app は SVG を根の大きさの 2 倍で 1 回だけ絵にするので、根が小さいと大きく出たときにじむ)。marks の
  座標は表に出る大きさの px で書く
- 動きは SVG の中でなく marks で重ねる。pulse・dot の period はミリ秒で書く (秒で書かない。`panel-figures.md` の「動きの置き方」)
- panel の image は静止画として描かれ、SVG の中の JS も SMIL も CSS の動きも動かない。場面を順に流す説明・押して案を見比べるものは
  panel に出さず、scratchpad に 1 ファイルの HTML で作り (SKILL.md の 6. の表)、panel の「いま」にその場所を書く (Dev Tracker を使う
  ホストで会話のチケットに埋め込む手は、足し分の skill `pjp-hc-hub-private` (skill の一覧にあれば) の手)
- panel の外 (HTML・ほかの文書) で図を動かして見せたいときは、`pjp hub bake '<正本の絶対パス>' <節の id>… --out '<scratchpad>\baked'`
  で、marks を SVG の中の CSS の動きに焼いた写しを作れる (flow は線の上を流れる点・pulse は点滅する枠・dot は行き来する点・label は焼いた
  時点の字。動きを減らす設定では止まる)。ミニ絵の図のパス (`fig/mini-<名前>.svg`) を渡すと、焼かずに写す。図は正本のフォルダ (前の形は
  herdr-app の home の図のフォルダ) から読み、panel の図は書き換えない。写しの根の width・height は、表に出る大きさ (節の width・height・ミニ絵の 200×80)
  に戻して書く (panel の図は 4 倍。`panel-figures.md` の「細かさ」)。`--out` が panel.json のフォルダか herdr-app の home の中なら、何も書かずに
  終了コード 2。`!!` の行 (焼けない mark・theme の名前で書いた色・100 ms より短いか 24 時間より長い period・節と SVG の縦横の比の違い・粗い図 (根が「細かさ」の倍率より小さい)・
  表に出る図で 10 px より小さい字・箱か字の行の多すぎるミニ絵) は panel の図のずれと読みにくさの合図なので、正本か SVG を直す
  (`note:` の行は知らせだけ。`pjp hub --help`)。写しは panel に載せない (panel は SVG の中の動きを描かず、marks と二重になる)
- font-family は名前を引用符で囲む。囲まないと、日本語を混ぜた行が別の字体に落ち、`~` と `\` が化ける (囲んでも Yu Gothic UI は
  `\` を `¥` の形で描く (panel で確かめた 2026-11-18) ので、図のパスは `/` で区切る。`panel-figures.md` の「大きさと字」)
- SVG の色は theme に従わないので、暗い theme 向きに描く (`panel-figures.md` の「色」)
- 書いたら XML として読めるかを見る: `[xml](Get-Content -Raw '<SVG の絶対パス>') | Out-Null` (読めなければ例外が出る。文の中の
  `<`・`&` は `&lt;`・`&amp;` にする)。marks が図の箱と線に合っているかは `panel-figures.md` の「確かめる」の script で見る

## ミニ絵 (箇条書きの項目の下の小さな図)

markdown の節の箇条書きの、複雑な項目にだけ、その下に小さな図 (ミニ絵) を出せる (ユーザーの承認 2026-11-19)。mod が markdown の
節の `text` を絵だけの行で切り、前の文・ミニ絵・後ろの文の順に縦に並べる。描き方と雛形は `panel-figures.md` の「ミニ絵」。

- 使えるのは、配った mod の頭のコメントに `ミニ絵:` がある間だけ (「当てる順と、古い mod のとき」の 1 行)。無ければ絵の行を書かない
- 付けるのは複雑な項目 (流れ・前と後・分岐・3 つ以上がかかわる) だけ。文で足りる項目には付けない。1 回の書き直しで 3 枚まで
  (取り決め 2026-11-19)
- 絵を付ける項目の詳細の最後の行のすぐ後ろ (次の見出しの項目の前) に、絵だけの行を 1 行書く。前の空白は何個でもよく、後ろに字を
  続けない。panel.json の text では `"- **畳み方**\n  - Done・Canceled で、…\n  ![畳む前と後](fig/mini-fold.svg)\n- **データ**\n  - …"`
- ミニ絵は、すぐ上の行 (空の行は飛ばす) の字の頭にそろって出る。項目の詳細の後ろに置けば、詳細の字の頭から出る (絵の行の前の空白の
  数は見ない)

```markdown
- **畳み方**
  - Done・Canceled で、動くものが無いチケットは 1 行に畳む
  ![畳む前と後](fig/mini-fold.svg)
- **データ**
  - 新しい節の type work
```

- 図のパスは image の節の `src` と同じ決まり (正本のフォルダからの相対パス `fig/mini-<名前>.svg`。`/` で区切る)。図は
  `<scratchpad>\hub-panel\fig\mini-<名前>.svg` に置く (同じ名前で描き直してよい)。SVG を先に書き、その後で正本に絵の行を書いて出す
- 絶対パス・`..`・URL・空のパスは決まりの外で、mod はその場所に薄い字で「ミニ絵を出せない: <わけ>」を出す (図が無い・読めないときも)
- パスに空白と括弧を、説明に `]` を含めない。含むと絵の行とみなされず、ミニ絵にならずに文として出る
- 絵の行の後ろの文は、別の文として出る。後ろの文が項目の行 (次の見出しの項目・字下げした詳細・番号付きの項目) で始まれば、mod が
  元の段・記号・番号のまま続けて出す (後ろの文の頭に中身の無い項目の行を足し、TextView に続きとして読ませる)。項目でない行 (続きの
  文) で始まると、左の端からの別の文として出る (4 つ以上の空白で始まるとコード)。これは mod では直さないので、絵の行の後ろに続きの文を
  置かない (置く場所の決まりどおり、後ろは次の見出しの項目にする)
- 説明 (`![<説明>]` の字) はミニ絵の下に出ない。押すと出る小窓 (image の節と同じ。説明は小窓の説明に出る) と、ポインタを載せたときの
  ヒントにだけ出る。図の中の字だけで分かるように描き、説明は小窓で読む 1 行にする
- 形は 1 つ (幅 200・高さ 80 の 5:2)。mod は、置き場の幅 (ペインの幅から一覧・節のカード・Q&A の項目の余白と、絵の左の字下げを引いた幅)
  いっぱいの 16:9 の枠に収まるいっぱいで出す。5:2 は 16:9 より横長なので、右の端が置き場の右の縁に届く。ペインの境を動かしたとき・
  panel の文字の倍率 (− % +) を変えたときに追う (ユーザーの指示 2026-11-28: Q&A などのミニ絵は、16:9 の枠に
  収めたときに右の端が縁に届くまで大きく出し、panel の拡大・縮小に追う。2026-11-19 の取り決め
  の「大きさは 1 つ (100% で 240×96)・ペインの幅には合わせない」を替えた)。押すと出る小窓では 8 倍まで大きくなる。動き (marks) は
  付けない (取り決め 2026-11-19)。SVG は `viewBox="0 0 200 80"` にし、根の width・height をその 4 倍 (800×320) にする
  (`panel-figures.md` の「細かさ」。小窓の 8 倍と窓いっぱいのペインでは字の縁が少し柔らかいのを、ユーザーが受けた)
- 幅いっぱいに出すのは dotfiles の mod の直し (頭のコメントの「ミニ絵」の大きさの項に `16:9 の枠` の字がある mod) から。前の mod では
  今までどおり 240×96 (100%) で出る。書き方 (絵の行・SVG) はどちらも同じなので、見分けずに書いてよい
- 問いの body と図の caption には書かない (ミニ絵になるのは markdown の節の `text`・Q&A の答えの `a`・メモの `detail` だけ)

## 見た目を確かめる

- `herdr-app shot` は、窓に今出ている space とタブしか撮らない。子を立てた直後 (herdr-app 0.1.15 までは、`pjp child new` が
  子の space を窓に出す。0.1.16 からは space.new に `focus: false` を渡すので出さない) や、ユーザーが別の space・タブ
  (ハブの space の別の会話のタブなど) を見ているときに撮ると、panel は写らず、ユーザーの別の会話が写る
- ユーザーの画面は切り替えない (space や tab を替える command を打たない)。`herdr-app ls` で、この会話の端末
  (`$env:HC_TERMINAL_ID`) が入っている space と tab の id を引き、`herdr-app status` の JSON の `space`・`tab` がそれと同じに
  なるまで裏で待ってから撮る。PowerShell tool の run_in_background で次を流す (終わると知らせが来る)

```powershell
# <space>・<tab>: herdr-app ls で引いた、この会話の端末が入っている space と tab の id
# <dir>: 撮る先の scratchpad の絶対パス (panel のフォルダの外)
$deadline = (Get-Date).AddMinutes(40)
$done = $false
while (-not $done -and (Get-Date) -lt $deadline) {
  $s = herdr-app status | ConvertFrom-Json
  if ($s.space -eq '<space>' -and $s.tab -eq '<tab>') {
    Start-Sleep -Milliseconds 1200
    herdr-app shot '<dir>\panel-a.png' | Out-Null
    Start-Sleep -Milliseconds 500
    herdr-app shot '<dir>\panel-b.png' | Out-Null
    $s = herdr-app status | ConvertFrom-Json
    if ($s.space -eq '<space>' -and $s.tab -eq '<tab>') { $done = $true }
    else { Remove-Item '<dir>\panel-a.png', '<dir>\panel-b.png' }   # 撮る間に窓が替わった。見ずに消して待ち直す
  } else {
    Start-Sleep -Seconds 2
  }
}
if ($done) { '撮った: <dir>\panel-a.png・panel-b.png' } else { '40 分のうちに、この会話の space と tab が窓に出なかった' }
```

- `shot` も `| Out-Null` で流して待つ。`$null = herdr-app shot <png>` は待たず、撮ったファイルがすぐには無い (2026-11-18)
- 終わったら、撮った 2 枚を Read で見る。撮る先は scratchpad の絶対パス (panel のフォルダの外) にする。パスを省くと今の cwd
  (ハブの中) に `herdr-shot.png` を書く
- 別の会話が写った絵は見ずに消す (上の例は、撮った後に space か tab が替わっていたら消して待ち直す)
- 動きは、0.25〜0.7 秒あけて撮った 2 枚 (上の例の 2 枚) の同じ所を切り抜いて並べ、見比べる (PowerShell の System.Drawing)
- 狭いペインで中身がはみ出したら、スクロールの操作 (ポインタ) はせず、確かめたい節を上に寄せた panel.json で撮り直す
- ユーザーの画面で、ポインタやキーの自動操作は試さない (herdr-app の skill の決まり)
- `herdr-app check` は mod を直したときのもの。panel.json を替えるだけなら要らない

## mod を直したいとき

- 配った写し (`<home>\mods\pjp-hub-panel\`) は直さない。runner (Linux は setup の手順 `bootstrap-herdr-app`) の記録とずれ、次の
  `dotfiles apply` (Linux は `~/dotfiles/setup --update`) が衝突として出す
- dotfiles の `win/herdr-app/mods/pjp-hub-panel/` を直す子を立てる (`pjp-hc-child`)。直した版は merge の後に pull と
  `dotfiles apply` (Linux は `~/dotfiles/setup --update`) で届く (dotfiles の `win/README.md` の「herdr-app の mod」)
