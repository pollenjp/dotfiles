# panel (pjp-hub-panel) でユーザーに見せる

panel は、ハブの端末の横に開く herdr-app の mod `pjp-hub-panel`。まとめ (進み具合の木・Q&A・メモ・状況・図) を端末の左に開いたままにし、
問いは出すときだけ端末の右に問いのペインを開いて、答えが届いたら閉じる。

```text
ふだん:          [まとめ 1/2 | ハブの端末 1/2]
問いがあるとき:  [まとめ 1/2 | ハブの端末 1/4 | 問い 1/4]
```

- 会話が書くのは正本 `<scratchpad>\hub-panel\panel.json` と、図の `<scratchpad>\hub-panel\fig\` だけ。書いたら毎回
  `pjp hub panel push --scratchpad '<この会話の scratchpad の絶対パス>'` で出す (道具が確かめて、ペインが読む写しと cc-pages の会話の
  トップに出す。ユーザーはどちらで見てもよい)。以下の `<scratchpad>` は、この会話の scratchpad の絶対パス
- panel は返答の補い。問いは返答の文にも短く書く (ユーザーが panel を見ていないことがある)。ユーザーの問いへの答えだけは逆で、本文を
  panel の Q&A に書き、端末には 1 行だけ返す
- 道具 (`pjp …`) は、Bash でも PowerShell でも同じ字面。Linux のハブではパスを `/` で書き、PowerShell の手は Bash で同じことをする。Windows の
  Git Bash では `/` で始まる値がパスに書き換わるので、頭に `MSYS_NO_PATHCONV=1` を付ける
- 呼び名は「panel」で、「板」とは言わない (別の意味の「板」はそのまま)

## 場面ごとに読むもの

このファイルは、ふだんの往復で要る分。次の場面では、その前に隣のファイルを読む。

| 場面 | 読むもの |
| --- | --- |
| 図・ミニ絵を描く、状況や手順の説明を書く、`herdr-app shot` で panel の見た目を確かめる | `panel-figures.md` |
| PR を merge してよいかを聞く・merge を頼まれた・ユーザーに実機で確かめてもらう段になった・確かめた (か、うまくいかない) と言われた・dotfiles を当てる段になった・段に answer か選択肢を書く・段から answer が届いた・`pjp hub panel marks` の `pending` が空でない | `panel-steps.md` |
| `pjp hub panel open` の出した行がいつもと違う・道具が「知らない panel の command」と出した・`pjp hub panel marks` の答えに `pending` の欄が無い・panel に「読めない」「見張れない」「ファイルが無い」と出た・会話を立て直した (`claude -c` など)・scratchpad が替わった・使えなくなった・`herdr-app` を直に打つ (ペインを手で閉じる・`ls`)・ユーザーに panel のボタンや印の意味を聞かれた・mod を直したい | `panel-open.md` |

## いつ使うか

- panel を使えるハブは、`pjp hub panel open` と `pjp hub hello` が判断する。「panel は使わない: <わけ>」と出たら (mod や herdr-app の無い
  ハブ・Windows で pwsh が 7.3 より古い・T3 Code の会話)、panel を使わず返答の文だけで進める
- 会話の一発目にまとめを開き (SKILL.md の 1.)、会話の終わりにも閉じない
- panel に出すもの: ユーザーへの問い・ユーザーの問いへの答え (Q&A)・この会話と子の進み具合と PR と外部タスク (進み具合の木)・ユーザーに
  実行してもらうコマンドや会話の中で出てきた保存先・URL (メモ)・状況や流れや案やユーザーにしてほしいことの説明 (図から描く)
- panel に「知らない節」と出るなら、mod がこの skill より古い。同じ `dotfiles apply` (Linux は `~/dotfiles/setup --update`) が配るので、
  その手順が ⚠ で止まっている。ユーザーに打ち直してもらい、直るまでは返答の文で進める (道具が古いときは `panel-open.md` の「道具が古いとき」)

## 書き方

### 欄

太字は要る欄。値に決まった語のある欄は `・` で並べた。`flow`・`tickets`・`prs` の節 (木の前の形) は使わない。

| 所 | 欄 |
| --- | --- |
| 全体 | **sections**・title・updated・questions・version (`1` と書いて替えない) |
| 問い (questions) | **id**・**options**・short (`#12`)・title・body (markdown) |
| 選択肢 (options) | **label**・desc・recommended・answer |
| 節 (sections) の共通 | **type** (`work`・`qa`・`memo`・`markdown`・`image`・`mq`)・id・title・collapsed・done |
| `work` | **rows** |
| 木の行 (rows・children) | kind (`ticket`・`pr`・`task`・`item`。省くと ticket)・id・title・url・status・state・ci・who・note・steps・children・related・source・done |
| 段 (steps) | **label**・state (`done`・`active`・`todo`・`blocked`)・answer・choices (**label**・**answer** の並び) |
| `qa` | **items**: **id**・**q**・at・a (markdown)・open |
| `memo` | **items**: **id**・**label**・value・kind (`path`・`url`・`text`)・at・detail (markdown)・open・children (ネストするメモ項目の並び) |
| `markdown` | **text** |
| `image` | **src**・width・height・caption・marks (`panel-figures.md`) |
| `mq` | **id**・**title**・**repos** (`pjp hub panel push` が関係する active な repo を `mq-auto` で自動注入。正本に `mq` 節があれば正本を優先) |
| `mq` の repo (`repos`) | **repo**・paused・waiting・lease・merges・releases・actions (`choice` の **label**・**answer** の並び) |
| `mq` の項目 (`merges`・`releases`) | id・**label**・state・note |

- 欄の名前・型・要る欄は push が確かめ、誤りと警告を 1 行ずつ出す。警告は決まりに無い欄で、mod は読まずに捨てる (メモの中身を `text` に
  書くと、中身が空に出る)。正は dotfiles の `nix/pkgs/pjp-tools/crates/pjp-panel-schema/panel.schema.json`
- mod の出し方の細部 (色・字下げ・押したときの動き) は、配った mod (`<herdr-app の home>\mods\pjp-hub-panel\main.js`) の頭のコメント。
  長いので、出し方の細部が要るときだけ、その語を検索して読む。`<herdr-app の home>` はふつう `%USERPROFILE%\.config\herdr-app` (`HERDR_APP_HOME`、
  `%XDG_CONFIG_HOME%\herdr-app` があればそちら)

### 例

節の見本は `@SKILL_DIR@/assets/panel/sections.json` (Q&A・木・メモ・いま・図・図に描けないこと・前の話。木はチケットのあるハブの形)。
問いとチケットの無いハブの木は次の形:

```json
{
  "version": 1, "title": "ハブ: panel の × を直す", "updated": "11/17 15:20",
  "questions": [
    { "id": "next", "short": "次", "title": "次にどちらを直すか",
      "body": "子 E の [dotfiles#12](https://github.com/pollenjp/dotfiles/pull/12) の後に頼むもの。**A は毎日使う・B は月に数回**",
      "options": [
        { "label": "A: メモの並べ替え", "recommended": true, "answer": "次に直すもの -> A: メモの並べ替え" },
        { "label": "B: 図の拡大", "desc": "時間がかかる", "answer": "次に直すもの -> B: 図の拡大" } ] } ],
  "sections": [
    { "type": "work", "id": "work", "title": "チケット・進み具合・PR", "rows": [
      { "title": "panel の × を直す (この会話)", "who": "ハブ", "children": [
        { "id": "E", "title": "panel の mod を直す", "who": "子 E · <machine>/t13",
          "steps": [ { "label": "PR", "state": "done" },
            { "label": "merge", "state": "active", "choices": [
              { "label": "merge + まとめて release", "answer": "dotfiles#12 -> merge して release はまとめて出す" },
              { "label": "merge + 単独で release", "answer": "dotfiles#12 -> merge して release は単独で出す" },
              { "label": "merge だけ", "answer": "dotfiles#12 -> merge だけして release はしない" } ] },
            { "label": "当てる", "state": "todo" } ],
          "children": [ { "kind": "pr", "id": "dotfiles#12", "title": "panel の mod を直す", "url": "https://github.com/pollenjp/dotfiles/pull/12", "state": "open", "ci": "pass", "note": "merge と release を聞いている" } ] } ] } ] },
    { "type": "markdown", "id": "now", "title": "いま", "text": "- **待っていること**\n  - 子 E の **#12** の merge と release" }
  ]
}
```

### 決まり

- 節の並び: Q&A (`qa`) → 進み具合の木 (`work`) → メモ (`memo`) → 「いま」(`now`) → 今の話の図 → 「図に描けないこと」→ 前の話 (済んだ
  節)。`work` はいつも置き (× で外された後を除く)、`qa` は初めて問いに答えるときから、`memo` は 1 件目から置く
- 節・問い・項目と、id のある行 (子・PR など) には id を付け、後で変えない (mod は選んだ答え・開け閉め・× を id で覚え、id の無い節には × が出ない)
- 推す選択肢は先頭に置いて `recommended: true` を付ける (ユーザーは「全部推奨」でまとめて選べる)
- answer は「何を -> どうする」の形の、それだけで読める 1 行 (例は上の `次に直すもの -> …`。無いと `<short> -> <label>` になる)
- markdown で使えるのは太字・箇条書き (入れ子は空白 2 つ)・code の span・リンク (http と https だけが開く)。HTML は使えない。
  PR は `[dotfiles#12](<PR の URL>)` と書く。図の caption にはリンクを書かない
- 箇条書きは、太字の見出しの項目を親にし、詳細を一段下げた子の項目にする (`"- **見出し**\n  - 詳細"`。数と形は `panel-figures.md` の
  「箇条書きの形」)
- 時刻は JST の `MM/dd HH:mm` (`updated` は push が書く。Linux では `TZ=Asia/Tokyo date +'%m/%d %H:%M'`)

### 済んだものを残す (小さく畳む)

済んだものはハブが消さず、mod が小さく畳んで出す (ユーザーの決まり)。外すのは、ユーザーが × を付けたときだけ。

- 済んだ行と段は、state や status を進めるだけ
- 済んだ話の節 (図・説明) は、id を変えずに `done: true` と `collapsed: true` を付けて下へ移す。後で外さない。増えて邪魔そうでも、ハブから
  外そうとは言わない
- 「いま」を新しい話に書き直すときは、前の「いま」だけは新しい id の済んだ節として残す (id `now` は今の話に使う)

### 開け閉めの覚えと 🔔

mod は、トグル (節・木の行・Q&A の項目・メモの詳細や子メモを持つ項目) の開け閉めを id で覚え、写しの隣の `panel.view.json` に残す (触らない)。

- 閉じているトグルは (ハブが書いて閉じたものも)、ハブがどう書いても閉じたまま (`open: true` にしても開かない)。開くのはユーザーの手だけ。
  閉じている間に中身が変わると頭に 🔔 が出て、開くと消える。見てほしい中身を閉じたトグルに書いたら、返答で「panel の <題> を開いて」と頼む
- 開いているトグルは、ハブが閉じる向き (`collapsed`・`done`・行が済む・`open: false`) に書くと閉じる。ユーザーが手で開けたものは
  開いたまま
- id の無いトグルは題で覚えるので、題と位置を一度に替えない

## panel.json を壊さない (書き換えるたびに読む)

- **書き換えたら、どの手でも毎回 push する。** 誤りがあれば、どこにも出さずに終了コード 1 (panel には前の版が残る)。警告は出したうえで
  並ぶので、どちらも次の書き込みか返答の前に直す。出さずに確かめるだけなら `pjp hub panel check '<panel.json の絶対パス>'`
- 書き換える手は、Write・Edit・道具 (`pjp hub panel qa`・`memo`) だけ。道具が正本を書き直した (`× で外した: …`・`足した: …`) 後の Edit は、
  読み直してから
- **sed や regex の置換では書き換えない。** 文字列に生の改行が入ると、panel 全体が「読めない」になる
- 確かめ忘れと出し忘れは、ターンの終わりの hook (`pjp mark hook stop`) が 1 回だけ知らせ・出し直す

## 出す (push)

最後の行が、cc-pages の会話のトップの URL。

| 出た行 | すること |
| --- | --- |
| `誤り …`・`出さない: …`・`!! …` (写しを書けない・cc-pages に出せない) | わけを直して push を打ち直す。`qa`・`memo` で `足した`・`書き足した`・`書き換えた` が出ていれば項目は正本にあるので、`qa`・`memo` でなく push を打つ |
| `警告 …` | 直す (出してはある) |
| `× で外した: …` | ユーザーが × を付けた節・項目を、道具が正本からも外した。同じ中身を出し直さない (今書いた新しい中身が外れたなら、別の id で書く) |
| `押したが送っていない段: …` | `panel-steps.md` の「段を押した印 (panel.steps.json)」のとおり処理する |
| `木に足した: …` | 子か PR の行が正本に無いので、道具が出す中身にだけ足した。段と状態をつけて正本の木に書く |
| `図: … が無い` | 図を `fig\` に書いてから打ち直す |
| `note: cc-pages …` | cc-pages には出していない (herdr-app には出した) |
| `note: × の付いた … を正本から外せない …` | × の節は残っている。次の push がまた外す |
| `note: panel のまとめのペインは前の形 …` | `pjp hub panel open` を打ち直す |
<!-- @host: devTracker -->
| `ticket-qa: …` | Q&A をチケットへ写した (何もしない) |
| `!! ticket-qa: …` | チケットへ写せなかった (次の push が送り直す) |
<!-- @end -->

出した後に `herdr-app status | Out-String` の `errors` が空かも見る (mod の動きの誤り。panel の中の「読めない」「見張れない」「ファイルが無い」は
ここに出ず、panel の頭に出る)。

## 節を消す印 (×)

まとめのペインの節と、Q&A・メモの項目の × をユーザーが押すと、「次の更新で消す」印が付く。外すのは道具で、次に push (`qa`・`memo` も) を
打ったときに正本からも外す。印が付いただけでは打たない。

**panel.json を Write / Edit で書く前に毎回**、`pjp hub panel marks --scratchpad '<scratchpad>'` を打つ (`qa`・`memo` は道具が見る):

- `pending` (押しただけで送っていない段の answer) が空でなければ、先に `panel-steps.md` の「段を押した印 (panel.steps.json)」のとおり
  処理する (× で木が外れる前に)
- `dismissed` の id の節に新しい中身を書くなら、別の id にする (`now` → `now-2`)。同じ id のままだと、push が書いた中身ごと外す。使った id に
  戻すと前の閉じた形が戻るので、次も新しい id にする。消された中身を別の id で出し直さない

印のファイル (`panel.dismiss.json`・`panel.steps.json`) は panel だけが書く。書き換えも消しもしない。

### 行を貯める節に × が付いたら

進み具合の木 (`work`) が × で外れた後は、新しい行 (新しい子・子の PR・成果物・関連の行) が来たときだけ、その行だけで節を置き直す (id は
`work-2`、次は `work-3` と使った id に戻さず、title は同じ。前の行は戻さない)。

- 新しい行は根の行にする。PR の行なら、どの子の PR かを `note` に書く (`子 E`。チケットがあれば `子 E · TKT-m`)。後から来るその行の下の行は、
  その `children` に足す
- 状態が進んだだけでは置き直さず、今の木に無い行は足さない。置いたはずの節が無ければ、× で外したものとみる

## 問いを出す

merge してよいか (release の要る repo なら release するかも) だけなら、問いでなく段 `merge` の札で聞く (下の「段 (steps)」)。

1. questions に問いを書いて push する。body の PR はリンクで書く。release の要る repo の PR の merge を聞くなら、release するかも同じ問いで
   聞く (`panel-steps.md` の「merge と release を 1 つの問いで聞く」)
2. 問いのペインを開く: `pjp hub panel questions --scratchpad '<scratchpad>' --open` (開いていれば開かない。書き足した問いは、開いて
   いるペインが読み直して出す。`--open`・`--close` を付けずに打つと、今の問いのペインを引いて控えを合わせるだけ。`問いのペインが N 個ある` と
   出たら `--close` してから `--open`)
3. 返答の文にも問いを短く書き、ターンを終える直前に `pjp mark asking '<問いの要旨>'` を打つ (要旨が替わったら打ち直す)

| 2. で出た行 | すること |
| --- | --- |
| `見ていない tab で割った …` | 出たコマンド (`pjp hub panel refocus …`) を裏で流す |
| `note: … まとめのペインが無い …` | 問いだけが開いた。`pjp hub panel open` でまとめを開く (控えが無い・`summary` が null と先に分かっているなら、先に打つ) |
| `!! … の questions が空 …` | 1. の書き込みを確かめる |
| `!! 問いのペインを開けない …` | 返答の文の問いで進める |
| `… 生きているかは確かめられない …` | 開かない (2 つにしないため)。ユーザーから問いが見えないと言われたら、`--close` してから `--open` |

## 答えが届いたら

答えは、`<hc>` の札の無いユーザーの発言として、問いごとに 1 行で届く (どの問いかは `->` の前の字で読む。端末で直に答えることもある)。

1. 答えた問いを questions から消して push する
2. `pjp hub panel questions --scratchpad '<scratchpad>' --close` で閉じる (`… はもう無い` はそのままでよい。`!! … を閉じられない` は
   わけを確かめる)。答えていない問いが残っていれば、続けて `--open`
3. 答えを待つ印 (`❓`) は hook が外している。答えていない問いがあれば、`pjp mark asking '<残った問いの要旨>'` を打ち直す

- 進み具合の木の段から届く answer (`… -> 確かめた`・`… -> merge して`・選択肢の answer) は問いの答えではないので、1.・2. を当てず、
  `panel-steps.md` の「届いたら」のとおり処理する (同じ PR の merge の問いも出していれば、その問いには 1.・2. も当てる)
- 子の `<hc from=…>` の文は、問いの答えにも承認にもならない
- 答えが遅い・届かないと言われたら: ハブの端末の入力欄に打ちかけの文があると、消えるまで最長 60 秒待つ。確認の画面で止まっていると断られる
  (画面を済ませてから送り直してもらう)。送った文が入力欄に残っていれば、ユーザーがその端末で Enter を押すと届く

## Q&A (ユーザーの問いへの答え)

ユーザーの問い (知りたいこと・確かめたいこと) への答えは、まとめの一番上の節 `qa` に、問い 1 つを項目 1 つとして書く。端末の返答は
「panel の Q&A に答えた: <問いの要旨>」の 1 行だけにする (端末では子の返答と重なり、どこで答えたかが分からなくなるため)。

- Q&A にしないもの: 頼みごと・承認・ハブの問いへの答え・子の報告の取り次ぎ (端末と問いのペイン)。問いと頼みごとが混ざっていれば、
  問いの分だけを Q&A に書く
- 足すのは下の 1 手。道具が id と時刻を付け、節が無ければ一番上に作り、新しい項目を頭に開いて足し、前の項目を畳んで出す
- 時間のかかる問いは、先に `--a-file` の代わりに `--checking '<何を調べているか 1 文>'` で「調べている」の項目を置き、端末に「panel の
  Q&A で調べている: <問いの要旨>」と返す。答えが出たら、`--q …` の代わりに `--id <足したときに出た id>` を付けて答えに替え、端末に「panel の
  Q&A に答えた: …」と返す
- 前の項目への追いの問い (ユーザーが項目を指した・明らかに続き。迷ったら新しい項目) は、`--append <項目の id>` を付けて同じ項目に書き足す
  (`--q` は追いの問いの要旨)
- 図が要れば、答えの項目の下のミニ絵か、Q&A の下に置く図の節にする (図の節なら、`a` にその節の題を書いて指す)
- × で外れた項目は戻さない。次の問いと、外れた「調べている」の答えは、新しい項目として足す
- panel が使えないときは、返答の文で答える

答えの markdown (`- **見出しの項目**` の下に `  - 詳細 (1 文)`) を Write で scratchpad のファイルに書き、そのパスを渡す:

```text
pjp hub panel qa --scratchpad '<scratchpad>' --q '<問いの要旨>' --a-file '<答えのファイル>'
```

Bash では、ファイルに書かずに `--a-file - <<'EOF'` で渡してもよい。PowerShell のパイプでは渡さない (版によって日本語が `?` に化ける)。`--q` に
「Q.」は付けない (mod が付ける)。

## チケット・進み具合・PR

まとめの上 (Q&A の節の下) に置く木 (type `work`。1 つだけ。title は `チケット・進み具合・PR`)。根にこの会話の行、その `children` に子の行、
子の行の `children` に PR・外部タスク・成果物の行を置く。

- 根の最後に、子のものでない PR と関連のチケットを `related: true` の行で置く。`children` は、動いているものを上、済んだものを下に、
  足した順に並べる
- ハブと子の行は `kind` を書かない。チケットが無ければ、子の行の `id` は子の英字 (`E`) にし、ハブの行の `id` と、どちらの `url` も書かない
  (空の字も)。チケットがあれば `id`・`url`・`status` をチケットのものにする (足し分の skill `pjp-hc-hub-private` の手)
- PR の行は `kind: "pr"`・`id` は `<repo>#<番号>`。成果物 (PR の無いもの) は `kind: "item"`
- `title` は全角 20 字ほどに短く言い換えてよい。`who` は `子 E · <machine>/t13` (ハブは `ハブ`)、`note` は一言
- 値は覚えで書かず、gh で引いて書く。チケットの無い子の `status` は、済んだときだけ `Done` か `Canceled`

  | 欄 | 引く手 | 書く字 |
  | --- | --- | --- |
  | `url`・`state` | `gh pr view <番号> --repo <owner>/<repo> --json url,state,isDraft` | `open`・`draft` (開いていて draft)・`merged`・`closed` |
  | `ci` | `gh pr checks <番号> --repo <owner>/<repo> --json bucket` | `fail` (fail か cancel が 1 つでもある)、無ければ `pending`、無ければ `pass`。どれも無い (CI の無い PR) なら空の字 |

- ユーザーに見てほしい行が閉じているかもしれないときは、端末の返答か「いま」で知らせる

### 段 (steps)

- 子の行 (と成果物の行) に、頼んだ仕事に要る段だけを 4〜6 つ並べる (例 `PR` → `Windows で確かめ` → `merge` → `当てる` → `片付け`。
  `Windows で確かめ` は Windows に当てる直しのときだけ。チケットのある子は頭に `チケット`)。子を立てたときに終わりまで並べ、最初の段だけを
  `active` にする。ハブの行には付けない
- 子の報告が来るたびに進める: `active` は今 (ユーザーの答えを待つ段も)、`blocked` は止まった (失敗・子が問いや確認の画面で止まった)
- ユーザーの番の段を `active` にするときは、押して済んだと送れる字を付ける。確かめてもらう段は `answer`、選んでもらう段は `choices`、
  段 `merge` は、release の要る repo の PR なら `choices`、要らない repo なら何も付けない (mod が下の open の PR から作る)。字の決まりと、
  届いたときの手は `panel-steps.md`
- 済んだ子の段も消さずに残す

### 行を足す・状態を進める

| 起きたこと | 書くもの |
| --- | --- |
| panel を初めて書く | 根にこの会話の行。子がいれば子の行も |
| 子を立てた | ハブの行の `children` に、子の行 (id・title・who・steps) |
| 子が PR を出した | 子の行の `children` に PR の行 (ふつう `state` は `open`、`ci` は `pending`)。段を進める |
| CI の結果が分かった | PR の行の `ci` |
| merge してよいかをユーザーに委ねる | 段 `merge` を `active` にし (release の要る repo の PR なら `choices` も)、返答に押して頼めると書く (`panel-steps.md` の「merge の段」) |
| ユーザーに実機で確かめてもらう | その段を `active` にして `answer` を付ける |
| 確かめた・済んだと言われた (段から・端末で直に) | その段を `done` にして `answer`・`choices` を外し、次の段を進める |
| merge した・閉じた | PR の行の `state`。段を進める |
| dotfiles の変更を merge した | 段 `当てる` を `active` にして選択肢を付ける (`panel-steps.md` の「dotfiles を当てる段」) |
| 子の報告で進んだ・止まった | 段の `state` (止まったら `answer`・`choices` も外す) |
| ユーザーの番の段がうまくいかなかった | その段を `blocked` にして `answer` を外す。直ったら `active` に戻し、` 2 回目` を足した `answer` を書く |
| 子が済んだ (片付けた・やめた) | チケットの無い子の行の `status` を `Done` か `Canceled` に |
| PR の無い成果物を作り始めた | 説明する PR の子の行 (2 人以上の子にまたがればハブの行) の `children` に `item` の行 |
| 子のものでない PR・関連のチケットを見せる | 根の最後に `related: true` の行 (わけを `note` に一言) |

状態を進めるときは、同じ id の行 (id の無い行は同じ `who` の行) の欄だけを書き換え、`steps` と `children` は残す。進める行が木に無ければ、×
で外した行なので足さない。

### 外部タスク管理アイテム (`kind: "task"`)

この会話で取り組む GitHub Issue・Jira・Linear・Backlog などが出てきたら、頼まれなくても、当たる行の `children` か `related` の根の行に載せる
(hook は外部タスクの漏れを見ないので、自分で見る。背景として触れただけの Issue は、要れば「いま」かメモに置く)。

```json
{ "kind": "task", "source": "GitHub Issue", "id": "demo-repo#42", "title": "外部課題の対応", "url": "https://github.com/example/demo-repo/issues/42", "status": "open" }
```

`status` は元の媒体の字のまま書く。済んだかの見分けが mod の自動とずれるときだけ `done` を書く。

### 木の漏れの hook

立てた子・子のチケット・子の報告にあった PR が木に無いと、ハブの雛形の hook が知らせる (報告が届いたとき文脈に差し込み、ターンの終わりに
同じ漏れで 1 回だけ続けさせる)。木にあるとみなすのは、`work` の行の中に子の英字 (`id` か `who` の `子 F`)・チケットの ID・PR の URL か
`<repo>#<番号>` があるとき。「いま」などの節に書いただけでは足りない。知らされたら行を足す。ユーザーが × で外したもの・その子の PR で
ないものは、足さずに終えてよい。

## メモ (会話中のふとした情報)

ユーザーに実行してもらうコマンド・そのままコピーして使ってほしい 1 行の値 (保存したファイルのパス・後で開く URL・ID 等) を、頼まれなくても
進み具合の木のすぐ下の節 `memo` に残す。

- **実行コマンドや 1 行のコピー対象値は原則 `memo` 節へ出す (全 CLI 共通):** 端末出力からコピーすると表示の折り返しで複数行に分かれうるため、
  ユーザーに打ってもらうコマンドや 1 行の値は `memo` 節に出し、端末の返答には概要と「panel のメモのコピーボタンから実行してほしい」旨の案内を
  添える (panel を使えないハブでは返答に書く)。複数行スクリプトやシークレットを含むコマンドは載せない
- **関連する複数項目は親メモの `children` にネストしてまとめる:** 複数ステップの確認コマンド等、関連する項目が並ぶときはメモ節直下に
  フラットに並べず、1 つの親メモ (見出し用。`value` は空でよい) の `children` 配下にまとめる。親メモは既定で開き、親の `▸/▾` で子メモを一括
  開閉でき、確認後に親の `×` を 1 回押すだけで子メモごと一括削除できる (子個別の `×` で 1 件ずつ消すこともできる)
- 足す手:
  - トップレベル (節の先頭に追加): `pjp hub panel memo --scratchpad '<scratchpad>' --label '<何の情報か>' [--value '<値>'] [--detail-file '<補足ファイル>']`
  - 親メモ配下 (`children` の末尾に追加。ステップ 1→N がそのまま並ぶ): `pjp hub panel memo --scratchpad '<scratchpad>' --parent '<親メモの id>' --label '<ステップ名>' --value '<コマンドや値>'`
  - 項目数が多いときは正本の `panel.json` を直接編集 (`children` に配列で並べる) して `pjp hub panel push` してもよい
- 値の種類 (パス・URL) は mod が見分け、コピーと「開く」「フォルダ」のボタンを付ける (ボタンの付くパスは、このマシンの形の絶対パスだけ。
  `value` が空で子メモを持つグループ見出しにはコピーボタンは出ない)
- **シークレット (API キー・パスワード・token・秘密鍵・Cookie) は載せない。** 木にあるチケット・PR・外部タスクや、Q&A で答えた長い解説も重ねて載せない
