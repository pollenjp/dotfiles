# panel (cc-pages の会話のトップ) でユーザーに見せる

Orca のハブには herdr-app の mod `pjp-hub-panel` が無い。代わりに、cc-pages の会話のトップ (`/s/<session id>/`) を Orca の内部
ブラウザのタブで端末の横に開き、ハブの会話が毎ターン panel を書き換える。panel の JSON の形は herdr-app の panel.json と同じで、
cc-pages が描く。

```text
ハブの会話 ──Write──> <scratchpad>\hub-panel\panel.json      (書くのはハブの会話だけ)
     │
     └─ pjp mark panel '<panel.json>' ─┐
                                        ├─> 進み具合の木 (type work) を差し替えた写し ─> cc-pages panel --session <id> --stdin
Stop の hook (pjp mark hook stop) ─────┘        (子の Orca の worktree・子に結んだ PR)
                                                                     │
Orca の内部ブラウザのタブ (/s/<session id>/) <── panel が変わると読み直す ┘
```

- URL は会話の中で変わらない (cc-pages が session id から会話のトップへ送る)。毎ターン新しいページを作らない
- `pjp mark panel` (Orca の形) は panel.json を読み (JSON として読めなければ出さずに終了コード 1)、type `work` の節を道具が引いた
  進み具合の木に差し替え、`updated` を今にして `cc-pages panel` に渡す。panel.json のパスは控え (`pjp` の state の `orca-panel\`) に
  残り、Orca のハブの雛形の Stop の hook (`pjp mark hook stop`) がターンの終わりに同じ形で出し直す (子の状態と PR を追いつかせる)
- 道具は panel.json を書き換えない。ハブの会話が書いた中身の、type `work` の節だけを写しの中で差し替える
- cc-pages が PATH に無い・cc-pages に `panel` のサブコマンドが無い (古い cc-pages) ときは、`pjp mark panel` が `note:` を出して
  何もせずに 0 で終わる。そのときは panel を使わず、返答の文だけで進める (hook も何もしない)

## 開く (会話の始め)

チケットを決めて `pjp mark name` を打った後、最初の返答の前に開く。`cc-pages` が PATH に無ければ開かない。

1. `<scratchpad>\hub-panel\panel.json` に初めの中身を Write で書く (下の「書く」。初めは title と「いま」の節だけでよい)
2. `pjp mark panel '<panel.json の絶対パス>'` を打つ。最後の行が会話のトップの URL (`http://…/s/<session id>/`)
3. その URL を、Orca の内部ブラウザのタブで端末の右に開く (ユーザーの指示: 案 A。開いたタブはユーザーが閉じてよい):

   ```text
   orca tab create --url '<URL>' --split right --json
   ```

   - 横にブラウザのペインがもうあれば、Orca はそのペインのタブとして開く (ペインを増やさない)。キーボードは端末に残る
   - 答えの `result.browserPageId` を `<scratchpad>\hub-panel-tab.json` に控える (`{"page": "<browserPageId>", "url": "<URL>"}`。panel の
     フォルダの外)。会話が要約された後に開いたかを確かめるときは、`orca tab list --json` にその page があるかを見る。無ければ
     (ユーザーが閉じた) 開き直さず、返答で URL を渡す
   - `orca tab create` が断ったら (Orca が古い・タブを開けない)、返答に URL を書いてユーザーに開いてもらう
4. 返答の 1 行目に「panel: <URL>」と書く (ユーザーがタブを閉じても開き直せる)

`/clear` などで session id が替わったら、会話のトップも替わる。新しい session で 1. から開き直す (前のタブは前の会話のまま残る)。

## 書く (毎ターン)

問い・状況・子の進み具合・比べる案・ユーザーにしてほしいことが変わったターンは、返答の前に panel.json を書き直して
`pjp mark panel '<panel.json の絶対パス>'` を打つ。変わらないターンは打たなくてよい (子の状態と PR は Stop の hook が追いつかせる)。

- panel.json は scratchpad の panel だけのフォルダ (`<scratchpad>\hub-panel\panel.json`) に、全体を Write で書くか Edit で直す。
  sed や regex の置換で書き換えない (JSON の文字列に生の改行が入る。pjp-hc-hub の `references/panel.md` の「panel.json を壊さない (書き換えるたびに読む)」の罠と
  同じ)。`pjp mark panel` が JSON として読めないと言ったら、その場で直して打ち直す
- panel に書いたうえで、返答の文にも要点 (問い・ユーザーにしてほしいこと・決めたこと) を短く書く。ユーザーが panel のタブを
  見ていないことがあり、panel の問いを押しても答えはハブへ届かない (下の「使わないもの」)
- ユーザーの問いへの答えは、Q&A の節に書き、返答にも答えの要点を書く (herdr-app のハブの「端末には 1 行だけ」は使わない)

### pjp-hc-hub の panel.md から使う所

pjp-hc-hub の `references/panel.md` の次の節を、そのまま使う (欄の意味・書く形・箇条書きの形):

| 節 | Orca での違い |
| --- | --- |
| 「書き方」 | 問い (questions) は描くだけで、選んで送る仕組みは無い。問いは返答の文で聞き、答えは端末で受ける。`herdr-app status` は見ない |
| 「済んだものを残す (小さく畳む)」 | そのまま (済んだ節は `done` と `collapsed` を付けて下へ移し、消さない) |
| 「Q&A (ユーザーの問いへの答え)」 | 項目の書き方はそのまま。PowerShell の雛形の消す印の処理は飛ばす |
| 「メモ (会話中のふとした情報)」 | そのまま |
| 「図」・「ミニ絵 (箇条書きの項目の下の小さな図)」 | 図の `src` は panel.json のフォルダから見た相対パス (`fig/<名前>.svg`。`pjp mark panel` が cc-pages に panel.json のフォルダを図の基準として渡す)。図は `<scratchpad>\hub-panel\fig\` に置く (herdr-app の home には置かない) |

### 進み具合の木 (type `work`) は書かない

type `work` の節は道具が書く。panel.json に書いても、出すときに外して置き換える。道具が書く木:

- 根: この会話 (ハブ) の行。`id` は Orca の worktree の名前の頭のチケット (`TKT-n`)、`title` は名前の残り、`who` は `ハブ`
- その下: 子の行。`pjp child new` の控えの子 (片付けた子は除く) と、この worktree を親に持つ Orca の worktree。`id` は子の worktree の名前の頭の
  チケット (無ければ子の英字)、`who` は `子 <英字> · <worktree のフォルダ名>`、`note` は Orca の worktree のコメント (`答え待ち: …` など)、
  `status` は worktree が completed なら `Done` (閉じた子も Done)。動いている子が上、済んだ子が下
- 子の下: 子の worktree に結んだ PR (`orca reference list` の PR。`pjp ticket pr` が子の worktree に結ぶ)。状態と CI は `gh pr view` で引く
- 段 (steps) は書かない。子の段の進み (Windows で確かめる・当てる など) は「いま」の節に書く
- 節は type `qa` の節の後ろ (無ければ一番上) に置く

## 使わないもの

pjp-hc-hub の panel の手のうち、次は herdr-app のペインと mod の仕組みなので Orca では使わない:

- ペインを開く・閉じる・入れ替える (`pjp hub panel open`・`pjp hub panel questions`・`pjp hub panel refocus`・`herdr-app do`)。開くのは
  上の「開く」の `orca tab create` だけ
- 押した印と消す印 (`panel.steps.json`・`panel.dismiss.json`)・開け閉めの覚え (`panel.view.json`)・段の answer と choices を押して送る手。
  cc-pages は描くだけで、押しても会話へは返らない (段の answer・× の印は描かれても届かない)
- 木の漏れの hook と、開いていない会話の hook (Orca の Stop の hook は木を書き直すだけで、ターンを続けさせない)
- `pjp hub bake`・`herdr-app shot` での見た目の確かめ (見た目はタブを見る)
