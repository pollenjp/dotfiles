# panel (cc-pages の会話のトップ) でユーザーに見せる

Orca のハブには herdr-app の mod `pjp-hub-panel` が無い。代わりに、cc-pages の会話のトップ (`/s/<session id>/`) を Orca の内部
ブラウザのタブで端末の横に開き、ハブの会話が毎ターン panel を書き換える。書き方と入口は herdr-app のハブと同じで (正は pjp-hc-hub の
`references/panel.md`)、ここには違いだけを書く。

```text
ハブの会話 ──Write──> <scratchpad>\hub-panel\panel.json と fig\   (正本。書くのはハブの会話だけ)
     │
     └─ pjp hub panel push --scratchpad '<…>' ─┐
                                               ├─> 正本を確かめ、木に足りない行を足した写し ─> cc-pages panel --session <id> --stdin
Stop の hook (pjp mark hook stop) ────────────┘    (子の Orca の worktree・子に結んだ PR)
                                                                     │
Orca の内部ブラウザのタブ (/s/<session id>/) <── panel が変わると読み直す ┘
```

- URL は会話の中で変わらない (道具が会話の id を session id にし、cc-pages がそこから会話のトップへ送る)。毎ターン新しいページを作らない
- `pjp hub panel push` (`pjp mark panel '<正本>'` も同じ) は正本を確かめ (誤りがあれば出さずに終了コード 1)、進み具合の木に道具が引いた子と
  PR のうち木に無い行を足し、`updated` を今にして `cc-pages panel` に渡す。正本のパスは控え (`pjp` の state の `orca-panel\`) に残り、
  Orca のハブの雛形の Stop の hook (`pjp mark hook stop`) がターンの終わりに木を引き直し、変わっていれば出し直す (子の状態と PR を追いつかせる)
- push は、出す中身の木に行を足すだけで、正本は書き換えない (正本に項目を書くのは、ハブが打つ `pjp hub panel qa`・`memo`)
- この会話に関係する active な `pjp mq` キュー (占有札・merge 待ち・release 待ち・paused 等) があれば、push / Stop の hook が
  cc-pages 互換の `markdown` 節 (`id: "mq-auto"`) を自動注入する (正本に既に `type: "mq"` または `id: "mq-auto"` があれば正本を優先。
  Orca の `worktree.comment` は `pjp mark asking` 用なので `pjp mq` では書き換えない)
<!-- @agent: codex -->
- hook は、ユーザーが `/hooks` で信頼するまで動かない (panel は、push を打てば出る)
<!-- @end -->
- cc-pages が PATH に無い・cc-pages に `panel` のサブコマンドが無い (古い cc-pages) ときは、道具が `note:` を出して何も出さない
  (`pjp hub panel open` は「panel は使わない」)。そのときは panel を使わず、返答の文だけで進める

## 開く (会話の始め)

チケットを決めて `pjp mark name` を打った後、最初の返答の前に開く (herdr-app のハブと同じ字面):

```text
pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'
```

道具がすること:

1. 正本 `<scratchpad>\hub-panel\panel.json` が無ければ初めの中身を書く (title は Orca の worktree の名前、節は無し。進み具合の木は出すときに
   道具が足す)。あれば書き換えない
2. 正本を出す (上の push と同じ)。最後の行が会話のトップの URL。cc-pages へ出せなければ「panel は使わない」と出して終わる
3. その URL を、Orca の内部ブラウザのタブで端末の右に開く (`orca tab create --url '<URL>' --split right --json`。ユーザーの指示: 案 A。開いた
   タブはユーザーが閉じてよい)。横にブラウザのペインがもうあれば、Orca はそのペインのタブとして開く。キーボードは端末に残る
4. 答えの `browserPageId` を `<scratchpad>\hub-panel-tab.json` に控える (`{"page": "<browserPageId>", "url": "<URL>"}`)。控えがあれば開かない:
   `orca tab list` にその page があれば「もう開いている」、無ければ (ユーザーが閉じた)「開き直さない」と出す

- 出た「返答の 1 行目に書く: panel: <URL>」のとおり、返答の 1 行目に「panel: <URL>」と書く (ユーザーがタブを閉じても開き直せる)
- `!!  タブを開けない (…)` (Orca が古い・タブを開けない) なら、返答に URL を書いてユーザーに開いてもらう

`/clear` などで session id が替わったら、会話のトップも替わる。新しい session で 1. から開き直す (前のタブは前の会話のまま残る)。

## 書く (毎ターン)

問い・状況・子の進み具合・比べる案・ユーザーにしてほしいことが変わったターンは、返答の前に正本を書き直して
`pjp hub panel push --scratchpad '<この会話の scratchpad の絶対パス>'` を打つ。変わらないターンは打たなくてよい (子の状態と PR は Stop の hook が
追いつかせる)。

- 正本は scratchpad の panel のフォルダ (`<scratchpad>\hub-panel\panel.json`) に、全体を Write で書くか Edit で直す。
  sed や regex の置換で書き換えない (JSON の文字列に生の改行が入る。pjp-hc-hub の `references/panel.md` の「panel.json を壊さない (書き換えるたびに読む)」の罠と
  同じ)。push が誤りの行を出して終了コード 1 なら、その場で直して打ち直す (誤りのある正本は出さない)
- panel に書いたうえで、返答の文にも要点 (問い・ユーザーにしてほしいこと・決めたこと) を短く書く。ユーザーが panel のタブを
  見ていないことがあり、panel の問いを押しても答えはハブへ届かない (下の「使わないもの」)
- ユーザーの問いへの答えは、Q&A の節に書き、返答にも答えの要点を書く (herdr-app のハブの「端末には 1 行だけ」は使わない)

### pjp-hc-hub の panel.md から使う所

pjp-hc-hub の `references/panel.md` の次の節を、そのまま使う (欄の意味・書く形・箇条書きの形):

| 節 | Orca での違い |
| --- | --- |
| 「書き方」と「panel.json を壊さない (書き換えるたびに読む)」 | 問い (questions) は描くだけで、選んで送る仕組みは無い。問いは返答の文で聞き、答えは端末で受ける。`herdr-app status` は見ない |
| 「Q&A (ユーザーの問いへの答え)」・「メモ (会話中のふとした情報)」 | 項目の書き方と手 (`pjp hub panel qa`・`memo`) はそのまま |
| 「チケット・進み具合・PR」 | 下の「進み具合の木 (type `work`)」 |
| 図とミニ絵 (`panel-figures.md`) | そのまま (push が cc-pages に正本のフォルダを図の基準として渡す)。shot は使わず、見た目はタブを見る |

### 進み具合の木 (type `work`)

正本に書いてよい (チケットの行・段・状態。書き方は pjp-hc-hub の `references/panel.md` の「チケット・進み具合・PR」)。書かなければ、道具が引いた
木がそのまま出る。書いたときは、道具はハブの書いた行を変えず、引いた子と PR のうち木に無いものだけを、出す中身の木に足す (足した行は push の
`木に足した: …` の行で出る。正本の木に一度出た子と PR は、外しても足し直さない)。道具が引く木:

- 根: この会話 (ハブ) の行。`id` は Orca の worktree の名前の頭のチケット (`TKT-n`)、`title` は名前の残り、`who` は `ハブ`
- その下: 子の行。`pjp child new` の控えの子 (片付けた子は除く) と、この worktree を親に持つ Orca の worktree。`id` は子の worktree の名前の頭の
  チケット (無ければ子の英字)、`who` は `子 <英字> · <worktree のフォルダ名>`、`note` は Orca の worktree のコメント (`答え待ち: …` など)、
  `status` は worktree が completed なら `Done` (閉じた子も Done)。動いている子が上、済んだ子が下
- 子の下: 子の worktree に結んだ PR (`orca reference list` の PR。`pjp ticket pr` が子の worktree に結ぶ)。状態と CI は `gh pr view` で引く
- 段 (steps) は書かない。子の段の進み (Windows で確かめる・当てる など) を見せるなら、正本の木の子の行に段を書くか、「いま」の節に書く
- 正本に work の節が無ければ、節は type `qa` の節の後ろ (無ければ一番上) に置く

## 使わないもの

pjp-hc-hub の panel の手のうち、次は herdr-app のペインと mod の仕組みなので Orca では使わない:

- ペインを開く・閉じる・入れ替える (`pjp hub panel questions`・`pjp hub panel refocus`・`herdr-app do`)。`pjp hub panel open` は Orca では
  タブを開く (上の「開く」)
- 押した印と消す印 (`panel.steps.json`・`panel.dismiss.json`。`pjp hub panel marks` は空を返す)・開け閉めの覚え (`panel.view.json`)・段の answer と choices を
  押して送る手。cc-pages は描くだけで、押しても会話へは返らない (段の answer・× の印は描かれても届かない)
- 木の漏れの hook と、開いていない会話の hook (Orca の Stop の hook は正本を出し直すだけで、ターンを続けさせない)
- `herdr-app shot` での見た目の確かめ (見た目はタブを見る。marks と図のずれを見る `pjp hub bake` は使う)
