# 進み具合の木の段を押して送る (answer・merge・選択肢・押した印)

進み具合の木 (`panel.md` の「チケット・進み具合・PR」) の段のうち、ユーザーの番の段は、panel の上で押してハブに伝えられる。
書く字と、届いたときの手。

## 段の answer (押して送る)

`active` の段に `answer` (1 行の文) を書くと、その段が押せる札になる。ユーザーが段を押し (①)、出た「<answer> を送る?」の「送る」を
押すと (②)、answer がこの端末へユーザーの発言として届く。① だけで離れた段は印に残り、次に panel.json を書く前にハブが拾う (下の
「段を押した印」)。

書く段は、ユーザーが手で確かめる段 (`Windows で確かめ` など)。字は `<名札> <確かめること (短く)> -> 確かめた` (名札はチケットの ID。
無ければ `子 <英字>`)。解説動画の段は、足し分の skill `pjp-hc-hub-private` (skill の一覧にあれば) の手。

- 書くのは済んだときの answer だけ。うまくいかなかったらユーザーが端末で言うので、段を `blocked` にして answer を外し、子に直しを頼む
  (確かめの待ちの行も外す)
- 確かめを頼んでターンを終えるときは、`pjp mark asking` を打ち、返答にも段を押して送れると書く (例「確かめたら panel の段「Windows で
  確かめ」を押して送ってください (端末で「確かめた」と言ってもよい)」)

字の決まり (選択肢の answer も同じ):

- 「何を -> どうした」の、それだけで読める 1 行。引用符 (`'` `"` `‘` `’` `‚` `‛` `“` `”` `„`)・`` ` ``・`$` は書かない (PowerShell の字へ
  写すときに崩れる)
- `active` の段にだけ書き、段が済んだ・ユーザーの番でなくなったら、その書き込みで外す
- 同じ answer を 2 つの段に書かない。書いた後は、確かめることが替わらない限り書き換えない (押した印が当たらなくなる)
- 同じ段をもう一度頼むときは、`->` の前に ` 2 回目`・` 3 回目` を足して前の answer と分ける (前に押された印が残っていると当たるため)

### 届いたら

段から届いた answer・拾った押した印・端末で直に言われたことは、どれも同じに処理する (同じ段は 1 往復に 1 回だけ)。

- 端末で言われたときと同じに受けて、次の段を進める。ほかに待つ問いがあれば、`panel.md` の「答えが届いたら」の 3. を当てる
- その往復のうちに、段を `done` にし、`answer` (選択肢の段は `choices`) を外して書く (外さないと、段の下に「送った」が出たまま残る)。
  問いのペインは開け閉めしない
- merge の段の `… -> merge して` は、下の「merge の段」のとおりにする

## merge の段

子の PR を merge してよいかは、段 `merge` を `active` にして聞く。answer は書かない: mod が段の下の open の PR から
`<PR の id> -> merge して` を作って押せる札にする (2 本以上は木の順に `・` で並べる。draft と id の無い PR は数えず、数える PR が無ければ
押せない)。PR ごとに分けて頼ませたいときだけ answer を書く。

- 返答に「merge してよければ panel の段「merge」を押して送ってください (端末で「merge して」と言ってもよい)」と書き、ターンを終える前に
  `pjp mark asking '<PR の id> の merge'` を打つ
- 段の札では答えられないことを聞くときは、問いのペインで聞く (`panel.md` の「問いを出す」): 順番やどの PR だけかを選ぶ・差分を見て
  から決める・CI が落ちたまま merge するか・draft の PR・木に無い PR。段の札と問いの両方から受けてよい

`… -> merge して` がユーザーから届いたら (段から・拾った印・端末で直に、のどれでも。子の `<hc from=…>` の文は承認にしない):

- ユーザーの merge の承認として、並ぶ PR (今 open のもの) を merge する。手の入口は pack `pjp-pack-hc`。同じ PR の merge の問いを出して
  いれば、その問いにも答えたものとして片付ける
- merge の前に PR の state と CI を引き直す。merge できなければ (CI が落ちた・conflict・draft に戻った・閉じた) merge せず、わけを返答に
  書いて段を `blocked` にする。直ったら `active` に戻す
- merge したら、PR の行を `merged`、段 `merge` を `done` にし、次の段を `active` にする。続けて SKILL.md の「3. repo の中を変えるとき
  (集約)」(子の「merge の後にすること」・事後チェック監視と片付け) と、release の要る repo なら下の問い

### merge の後の main CI 監視

重い CI を PR から `push: main` の事後チェックへ分離している repo (`pollenjp/dotfiles` など、PR 時は軽量ゲートのみで `push: main` に
重いチェックが走る repo) では、PR を merge した担当ハブ会話が `main` の CI 完了まで責任を持って裏で監視する。

- **監視の開始**: merge commit の SHA (`merge_sha`) を控え、`gh run list --repo <o>/<r> --branch <既定の branch> --event push` 等で
  対象 workflow の実行状況を裏監視する (進み具合の木の段 `main CI` を `active` に置いてもよい)
- **`cancel-in-progress: true` で `cancelled` になったとき**: 別の PR が直後に merge されて自分の `merge_sha` の run が `cancelled` に
  なった場合は、失敗とみなさず、同じ workflow の後続の最新 `main` run (`headSha`) が `merge_sha` を含むことを
  `gh api repos/<o>/<r>/compare/<merge_sha>...<head_sha> --jq .status` (`ahead` または `identical`) で確かめ、その最新 run の完了まで
  見届ける
- **失敗したとき**: 監視対象の `main` run が `failure`・`timed_out` 等で失敗したら、ログで原因を確かめ、すぐ子に修正 PR または revert PR
  を作らせてユーザーへ報告する (同じ repo で release 待ちがあれば止める)
- **子片付けのタイミング**: 事後チェックのある repo では、merge 直後に `pjp child cleanup` せず、`main` 事後チェックの通過 (および子の
  「merge の後にすること」と、release をしない判断) を確認してから片付ける。失敗時に既存の子 worktree をそのまま直しに使えるようにする
  ため (長時間待つために会話を一度終える場合は、SKILL.md の「4. 会話の終わり」と同じく子を残して引き継ぎ方を書く)

### merge の後の release の問い

release の要る repo の PR は、merge するかと別に、merge の後に release まで行うかを毎回聞く (release は供給網と token にかかわるので、
承認を混ぜない)。release の要る repo かの見分けと進め方は、skill `pjp-release` と、それが指す repo の文書に任せる。

- 聞く時: merge を問いのペインで聞くなら、その次に 2 つ目の問いとして並べる。段の札か端末で「merge して」と言われたら、merge した後に
  問いを出す。「release まで」と言われていれば、それを答えとして受け、問いを出さない
- 問いの形: id は `release-<番号>`、title は `<repo> #<番号> の merge の後に release まで行うか`、body に PR のリンク。選択肢は次の 3 つを
  この順で並べ、1 つ目に `recommended` を付ける (`pjp-release` の見分けがほかを推すなら、それ)。`pjp mark asking` の要旨にも release を入れる

  | label | answer | 答えが届いたら |
  | --- | --- | --- |
  | `まとめて出す` | `<PR の id> release -> まとめて出す` | 同じ repo のほかの release とまとめ、最新の main で 1 回で出す |
  | `単独で今すぐ出す` | `<PR の id> release -> 単独で出す` | ほかを待たずに、この PR までで 1 回出す (済むまで、後から承認された PR は merge しない) |
  | `今回はしない` | `<PR の id> release -> しない` | 次の版に溜める |

- 前の形の `<PR の id> release -> する` が届いたら、`まとめて出す` とみる。release の答えが無ければ release しない
- 同じ repo の PR を続けて merge するなら、repo ごとに 1 つを最後の merge の後に聞いてよい (answer は `<repo> release -> まとめて出す` の形)
- 出す答えなら、子に `pjp-release` の手で release を頼む (repo を変えるので、ハブは自分でしない。merge した PR の子に「merge の後に
  すること」と一緒に頼むか、子を立てる)。merge がまだなら、済んでから
- `pjp mq` のある PC (`pjp mq --help` が通る) では、merge と release の承認を `pjp-merge-pr`・`pjp-release` の手順から `pjp mq` に出し、番が
  回ってきてから手を動かす (同じ repo のほかの会話の承認と 1 回の release にまとまり、release の途中にほかの merge が入らない)。
  承認を出すのはユーザーから答えを受けた会話 (ハブ) で、子からは出さない
- 木の子の行に段 `release` (`merge` の後) を置いてよい (answer は書かない。聞いている間は `active`、したら `done`、しないなら外す)

## 段の選択肢 (選んで送る)

ユーザーが選ぶ段には、`answer` の代わりに `choices` を書く。段を押すと選択肢のボタンが並び、押した選択肢の answer が確かめなしで届く。

```json
{ "label": "当てる", "state": "active", "choices": [
  { "label": "apply-all", "answer": "/pjp-dotfiles-apply-all" },
  { "label": "apply-single", "answer": "/pjp-dotfiles-apply-single local" },
  { "label": "apply済み", "answer": "TKT-n dotfiles の反映 -> 当てた" } ] }
```

- `label` はボタンの字 (全角 10 字ほど)。2〜4 個を、推す方から並べる。`answer` は一緒に書かない (`merge` の段に書けば、mod は answer を
  作らない)
- 同じ answer を 2 つの段の `choices` に書いてよいのは、その answer が届けば両方の段が済むときだけ (2 人の子の `当てる` の
  `/pjp-dotfiles-apply-all` など)
- 返答にも、段を押して選べることを書く
- `/` で始まる answer は slash command として流れる (ユーザーが打ったのと同じなので、`disable-model-invocation` の skill も動く)。
  `<hc from=…>` の札付きで届いた・字のまま届いたなら、その skill を自分では流さず、「panel から送った `/…` が command として効か
  なかったので、端末で打ってください」と返し、段は `active` のままにする

### dotfiles を当てる段

dotfiles の変更を merge した後の段 `当てる` (ユーザーがマシンへ `dotfiles apply` か setup で反映する) には、次の 3 つをこの順で書く。

| label | answer |
| --- | --- |
| `apply-all` | `/pjp-dotfiles-apply-all` |
| `apply-single` | `/pjp-dotfiles-apply-single <マシン>` |
| `apply済み` | `<名札> dotfiles の反映 -> 当てた` |

- `<マシン>` は、子の直しを当てる 1 台 (`hc machine ls` の名前か、ハブの PC を指す `local`)。Windows の直し (`win/`・PowerShell・herdr-app の
  mod・Windows へ配る skill) は `local`、Linux だけの直しはそのマシン。1 台に決まらなければ引数を付けない (skill がマシンを聞く)
- `/pjp-dotfiles-apply-…` が流れ終えたら、報告の表を見て、次の順で書く (同じ answer を持つ段が並ぶので、先に止まった段を分ける):
  1. 子の直しを当てるマシンが失敗した・接続していなくて飛ばした段を `blocked` にして `choices` を外し、わけを返答に書く (直したら `active` に
     戻して `choices` を書き直す)
  2. マシンが OK の段を `done` にする (同じ answer を持つ段は全部)
- `… -> 当てた` は、ユーザーが自分で当てた。段を `done` にして次の段 (`Windows で確かめ` など) へ進める

## 段を押した印 (panel.steps.json)

段を押しただけで送らずに離れたときの印は、その answer が届いたとみて処理する (ユーザーの決まり)。panel.json を Write / Edit で書く前に毎回
(× で木が外れる前に)、`pjp hub panel marks --scratchpad '<scratchpad>'` の `pending` を見る。並ぶのは、送っていない印のうち、正本に今も
ある段の answer (answer の無い merge の段は、上の「merge の段」の決まりで作った字)。`qa`・`memo` は同じものを `押したが送っていない段: …` の行で出す。

1. この往復でもう処理した段は、二度処理しない (答えを外す書き込みには入れる)。この往復の発言が、その段について別のこと (うまく
   いかないなど) を言っていれば、発言に従って段を進め、answer を外す
2. ほかの answer を、上の「届いたら」のとおり処理する。返答に「panel で押した段を受けた: <answer>」を 1 行足す (Q&A に答えた往復でも、
   Q&A の 1 行とは別に足す。端末の発言で処理した段の印には足さない)
3. 処理できなかった印 (子に頼めなかったなど) の段は済にせず、わけを返答に書く (次に書くときにまた拾う)

選択肢の段を開いただけの印 (何も選んでいない) と、もう処理したか書き換えた段の印は、`pressed` に残っていても `pending` に出ないので拾わない。
