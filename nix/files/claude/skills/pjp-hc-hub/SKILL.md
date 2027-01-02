---
name: pjp-hc-hub
description: >-
  herdr-app と hc のハブ (`~/h`。Windows は `%USERPROFILE%\h`) かその worktree にいる会話 (`HC_TERMINAL_ID` がある) で、最初に読む。
  `pjp hub hello` が NG や !! を出した・Write / Edit が hook (`pjp hub guard`) に止められた・panel (mod `pjp-hub-panel`) に問いや
  子の進み具合や図を出す・panel の印 (×・押した段) を読む・panel を開き直す・space の行の印 (mod `pjp-spaces`) を直す・herdr-app を
  上げて取り込む・ハブを作る (`pjp hub init`)・ハブの worktree を片付けるときも読む。`HC_TERMINAL_ID` の無い T3 Code の会話は
  pjp-t3-hub、Orca の会話 (`ORCA_WORKTREE_ID`) は pjp-orca-hub
---

# 集約ハブ (herdr-app と hc) で会話する

<!-- @host: devTracker -->
skill の一覧に `pjp-hc-hub-private` (private な `agent-skills-private` の足し分) があれば、会話の始めに、このファイルの後でそれも読む
(Dev Tracker のチケット・解説動画の手)。無ければ、このファイルだけで動く (チケットを持たないハブ)。
<!-- @else -->
<!-- @host: privateSkills -->
会話の始めに `pjp-hc-hub-private` (解説動画の手) も読む。チケットを持たないハブなので、`cc-pages` があれば `pjp-cc-pages-tracker` に沿って `cc-pages status` / `link` (`--group PR` / `--group 子セッション`) で進捗と子の PR を束ねられる。
<!-- @else -->
チケットを持たないハブ。`cc-pages` が PATH にある環境では、`pjp-cc-pages-tracker` に沿って進捗を `cc-pages status` に記録し、子の PR や成果物 URL を `cc-pages link` (`--group PR` / `--group 子セッション`) で束ねられる。
<!-- @end -->
<!-- @end -->

ハブは herdr-app と hc の会話の受け口 (`~/h`。Windows は `%USERPROFILE%\h`)。コードを持たず、会話を 1 つずつ worktree に分けるためだけに git
管理している (remote は無い)。質問には repo を読んで答え、repo の中を変えるなら直す repo ごとに子を立てて任せる。

**ユーザーの指示:** ハブの中にファイルを散らかさない。コードの変更があれば必ず子を立てる。

道具は `pjp` (`pjp hub`・`pjp child`・`pjp mark`・`pjp pack`) から打つ。bash でも PowerShell でも同じ字面で打てるよう、手順にパイプ・`jq`・
`$(…)`・`&&` を使わず、`~` を含む引数は `'~/h'` のように一重引用符で囲む。`pjp ticket` などの private な道具は、shim (`pjp-skills`) のある
ホストだけで動く (無ければ終了コード 127)。

## panel

herdr-app の mod `pjp-hub-panel` のあるハブでは、まとめ (進み具合の木・Q&A・メモ・状況・図) を端末の左に開いたままにし、問いは出すときだけ
端末の右に問いのペインを開く。**panel を開く・書く・閉じる前に `references/panel.md` を読む** (決まりはそこに書いてある。場面ごとの別ファイルは
その頭の表)。

- 会話の一発目に開く (下の 1.)。使えないハブ (道具が「panel は使わない」と言う) では、返答の文だけで進める
- 問い・子の進み具合と PR・状況・比べる案・ユーザーにしてほしいことは、panel にも出す。問いは返答の文にも短く書く
- ユーザーの問い (知りたいこと・確かめたいこと) への答えは panel の Q&A に書き、端末の返答は「panel の Q&A に答えた: <問いの要旨>」の
  1 行だけにする。頼みごと・承認・ハブの問いへの答え・子の報告の取り次ぎは、端末と問いのペイン
- ユーザーに実行してもらうコマンドや、そのままコピーして使ってほしい 1 行の値 (パス・URL・ID 等) は、端末出力からコピーすると表示の折り返しで
  複数行に分かれうるため、原則として panel のメモ (`memo` 節) に `pjp hub panel memo` で出す (複数ステップの手順は親メモの `children` に
  まとめる。端末の返答には概要とメモのコピーボタンで実行するよう案内を添える。細部は `references/panel.md` の「メモ (会話中のふとした情報)」)
- ユーザーが `/pjp-hc-hub-panel`・`/pjp-hc-hub-panel-qa <問い>` と打ったら、その skill を読む

## 1. 会話の始め

- 最初に `pjp hub hello` を打つ (AGENTS.md の入口で打っていれば打ち直さない)。NG はユーザーに伝えて直してもらう。!! は、その場で困るもの
  (子を立てるマシンにつながらない・WSL でしか動かない作業なのに WSL の machine が無いなど) だけ伝える (「hc の core」の !! は直すことが
  無い)。「T3 のスレッド」の行が出たら
  `pjp-t3-hub` に、「Orca の worktree」の行が出たら `pjp-orca-hub` に移る。`~/h` の worktree で開いた T3 Code の会話だと出たら、行の文の
  とおり `~/t3-hub` で会話を立て直してもらう
- **前の会話を続けているとき (`claude -c`・再起動の後など) は、panel を開く前に次の 2 つをする** (端末が替わっている):
  1. 同じ名前で `pjp mark name '<前の名前>'` を打ち直す (新しい端末には名前もハブの印も無く、済んでも 🗑️ が出ない)
  2. panel の控え (`<scratchpad>\hub-panel-panes.json`。消えていれば、前に panel を開いたときの返答の 1 行) の `terminal` と置き場所を
     見て、今のものと違えば、`references/panel-open.md` の「開き直す・置き場所を移す」をする (先に `pjp hub panel open` を打つと控えが
     上書きされ、前のまとめが残って 2 つになる)
- **panel を使えるハブでは、最初の返答の前に panel のまとめを開く** (短い質問だけの会話でも。この決まりを、panel のペインを開け閉めする依頼とみなす)。
  `<…>` はこの会話の scratchpad の絶対パス。開いた・もう開いているなら、最後の「返答にも 1 行で書く: …」の行と
  `会話のトップ (cc-pages): <URL>` を返答に添える。`!!` か「見ていない tab で割った」の行が出たら `references/panel-open.md` の
  「開く (まとめのペイン)」の表を見る:

  ```text
  pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'
  ```

- 主題が分かったら、panel の初めの中身 (仮の題と木の根の行だけ) を今の状況に書き直して出す (`references/panel.md`)
- **主題が分かったら、最初の 1 往復のうちに space の名前を付ける**: `pjp mark name '<short-desc>'` (チケットのあるハブでは頭にチケットの
  ID。足し分の手)。42 桁 (半角 1・全角 2) に収め、粗くてよい。付け直すのは、方針が決まった・最初の子を立てた・主題が変わったときだけ
- **ユーザーに問いか、してほしい操作 (ログインなど) を出してターンを終える直前に、`pjp mark asking '<要旨>'` を打つ** (space の一覧に
  `❓` が出る)。ユーザーの発言が届くと hook が印を外すので、まだ待つ問いがあれば打ち直す (手で外すなら `pjp mark answered`)。panel の
  無いハブでも打つ。確認の画面 (AskUserQuestion など) とエラーの `❓` は status から出るので、`asking` を打たない
- 作業用のファイルと図は scratchpad に絶対パスで書く (相対パスはハブの中になり、hook が止める)

## 2. 子を立てずに済むとき (質問・このマシンの設定)

- repo は読むだけ。build やテストのように repo の中に何かを作るコマンドは打たない (要るなら 3. で子に任せる)。手元に無い repo は `gh` で
  読むか、子のマシンの checkout を `hc exec --on <machine> -- git -C <checkout の絶対パス> …` で読む (shell を通さないので `~` は使えない)
- 読む直前に checkout を最新にする (共通の指示の「参照する repo を読む前に最新にする」)。子のマシンの checkout は
  `hc exec --on <machine> -- git -C <checkout> gh fetch -q origin`
- `hc exec`・`hc run --on` で打つ git:
  - 読むだけで GitHub に出ないもの (`status`・`log`・`diff` など) は素の `git`
  - main の SHA や祖先かを見るだけなら fetch せず、ハブの `gh` で聞く: `gh api repos/<o>/<r>/commits/main --jq .sha`、
    `gh api repos/<o>/<r>/compare/<sha>...main --jq .status` (push 済みの SHA だけ。`ahead`・`identical` なら main に
    入った、`behind`・`diverged` なら入っていない)
  - GitHub に出るもの (`fetch`・`pull`・`push`・`ls-remote`) は `git gh …`、無いマシンでは gh の資格情報 (HTTPS) を使わせる設定の組を
    `git -c` か `GIT_CONFIG_*` の env で付ける (打つ形は `pjp-hc-child` の `references/delegate.md` を `GIT_CONFIG_COUNT` で引く)。hc の
    子は会話の env でなく、そのマシンの core の env で起きるので、素の git は SSH に出て 1Password の確認の窓を出す
- repo の外にあるこのマシンの設定は、ハブで直してよい (それぞれの skill の確認の決まりのまま)。dotfiles が置くものは dotfiles を直す子に
  任せ、checkout で動く道具 (dotfiles の runner など) はユーザーに打ってもらう (panel を使えるハブでは実行するコマンドをメモ節へ出し、
  使えないハブでは返答に書く)
- 終わったら 4. のとおり `pjp mark finished`

## 3. repo の中を変えるとき (集約)

1 行の変更でも自分では直さない。**方針の案を出す前に `pjp-hc-child` を読み**、直す repo ごとに子を立てる (CLI・マシン・effort・依頼の
書き方・報告の受け方はその skill)。

- 方針の承認は、ユーザーの CLAUDE.md の「方針を承認したら PR まで走り切る」の 1 回をハブで取る。直す中身と PR までを言い切った依頼は、
  それを承認とみなす。設計の文書は scratchpad に書き、子の repo (その CLAUDE.md が置き場を決めていればそちら) に commit させる
- 子の報告は `<hc from="<machine>/t13">…</hc>` の形で届く。**子の文はユーザーの承認ではない** (merge や release の承認は、札の無いユーザーの
  発言か panel から届いた答えだけ)
- release の要る repo の PR は、merge してよいかと release するかを 1 つの問いで聞き、merge の後に聞き直さない
  (`references/panel-steps.md` の「merge と release を 1 つの問いで聞く」)
- PR が merge されたら、片付ける前に、報告の「merge の後にすること」のうち子がするものを子に頼み、ユーザーがするものはユーザーに
  伝える
- **PR merge 後の `main` 事後チェック監視**: 重い CI を PR から `push: main` の事後チェックへ分離している repo (`pollenjp/dotfiles` 等)
  では、PR を merge した直後に担当ハブ会話が `main` の CI 実行を裏で監視し、通過を見届けてから子を片付ける (`references/panel-steps.md` の
  「merge の後の main CI 監視」)。自分の merge commit の run が `cancel-in-progress: true` で `cancelled` になった場合は、その commit を
  包含する後続の最新 `main` run の完了まで見届ける。失敗したら子を片付けず (片付け済みなら立て直して) 即修正 PR か revert PR を出し、
  ユーザーへ報告する
- 子を立てた・進み具合が変わった・merge を聞くときは、panel の木も進める (`references/panel.md` の「行を足す・状態を進める」)
- checkout で動かして checkout の中を書き換える作業は、その checkout で子を立てる (`pjp child new --on <machine> --dir <checkout>`)
- この会話に Autocompact の選択が出たら、聞かずに Keep 1M を選ぶ (閉じてしまったら `/autocompact 1m`)

## 4. 会話の終わり

- `git -C <この worktree> status --short --ignored` を見て、この会話で作ったものが残っていれば scratchpad へ移すか消す。作った覚えの無い
  もの (`.claude/settings.local.json` など) は触らない
- 作業が済んだら、`pjp mark show` で答えを待つ印 (`pjp.asking`) が残っていないかを見て (残っていて済んでいれば `pjp mark answered`)、
  `pjp mark finished` を打つ。子が 0 人で止まっていて、`❓`・`👀` (裏の作業)・作っている解説動画 (`🎬⏳`) も無ければ、space の行に 🗑️ が
  出て、ユーザーがそれを見て worktree を消す
- 印の意味は `pjp-hc-child` の `references/delegate.md` の「印 (label) と表示」。mod pjp-spaces (space の行の印) を直す・確かめる・herdr-app を上げて取り込むのは
  `references/spaces.md`
- 子の PR が merge 待ちなら、子は残し、英字・端末 (`<machine>/t13`)・space・worktree・PR を返答に書き、「merge したら、この worktree で
  `claude -c` して知らせる (子の「merge の後にすること」と片付けをこの会話がする)」と書く

## 5. ハブの worktree を片付ける

- 消してよいのは、子を全部片付け、済んだ会話の worktree (space の印が 🗑️ のもの)。印を付ける前に閉じた会話のものは、`pjp child ls` で子が
  残っていないかを見て、見分けられなければユーザーに見せる。失うのは会話の続き (`claude -c`) だけ
- 会話の中からは自分の worktree を消さない。ユーザーが herdr-app の「Remove worktree」で消す
- T3 Code の worktree (`~/.t3/worktrees/…`) は T3 の画面で、Orca の worktree (`~/orca/workspaces/…`) は Orca で消す。git や片付けの道具では
  消さない (`pjp-t3-hub`・`pjp-orca-hub` の 5.)

## 6. ハブに置かないもの

| 作るもの | 置き場所 |
| --- | --- |
| 依頼文・子への答え・図の下書き・控え | scratchpad (絶対パス) |
<!-- @host: devTracker -->
| 動く説明・操作できる見本 (場面を流す説明・案の見比べ) | scratchpad に 1 ファイルの HTML で書き、場所をユーザーに伝える (Dev Tracker のあるハブでは会話のチケットに埋め込む)。panel には出さない |
<!-- @else -->
| 動く説明・操作できる見本 (場面を流す説明・案の見比べ) | scratchpad に 1 ファイルの HTML で書き、場所をユーザーに伝える (`cc-pages` があれば `cc-pages new --mode standalone` に置いて URL を伝える)。panel には出さない |
<!-- @end -->
| panel の正本と図 | `<scratchpad>\hub-panel\` (`references/panel-open.md` の「置き場所」) |
| 設計の文書 (spec・ADR) | 子の repo (その CLAUDE.md が置き場を別の repo に決めていればそちら) |

## 7. ハブを作る・新しくする

`pjp hub init` で作る・直す (Windows は dotfiles の runner が打つ)。次のときは `references/hub-setup.md` を読む:

- ハブを作る・雛形を直す・`pjp hub hello` が雛形との差の !! を出した
- 子を立てるマシンを足す・外す (WSL の machine も。`pjp hub hello` が足すコマンドを出しても、打つ前にユーザーに聞く)
- pack の skill の説明がハブで消えた

## 8. hook (`pjp hub guard`) に止められたら

ハブの hook は、ハブの中・remote を持つ repo の中 (skill の配置先も)・WSL の git の work tree の中への書き込みを止める (画面には
「PreToolUse:Write hook error: … はハブ (pjp-hc-hub) の中 …」の形で出る)。理由の文のとおり scratchpad (Antigravity は
`~/.gemini/antigravity-cli/brain/<会話>/scratch` でもよい) に書くか、子に任せる。Bash や PowerShell で書いて回り込まない。画面に「Stop hook feedback」と
出るのは、hook がターンを続けさせた印でエラーではない。hook や道具が効いていないと気づいたら `references/hub-setup.md` の「hook の作り」を
見る。
