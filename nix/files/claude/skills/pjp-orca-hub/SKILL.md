---
name: pjp-orca-hub
description: >-
  `ORCA_WORKTREE_ID` があり `HC_TERMINAL_ID` が無い会話 (Orca の端末の中) で、Orca のハブ (`~/o`。Windows は
  `%USERPROFILE%\o`) かその Orca の worktree (`~/orca/workspaces/o/…`) にいるときに、会話の最初に読む (ハブの AGENTS.md が
  そう指示する)。`pjp hub hello` の Orca の行 (Orca の worktree・Orca・Orca の repo の登録) が NG や !! を出したとき、Orca の
  ハブから repo を変える子を Orca の子 worktree で立てる・見る・問いに答える・片付けるとき、子の報告 (Orca の mail) が届いたとき、
  Write / Edit が hook (`pjp hub guard`) に「… はハブ (pjp-orca-hub) の中」「… は repo (…) の中」で止められたとき、Orca のハブを
  作る・直す (`pjp hub init --flavor orca`) とき、Orca のハブの panel (cc-pages の会話のトップを Orca の内部ブラウザで開き、
  `pjp hub panel push` で毎ターン出す) を開く・書く・出せないときも読む。herdr-app と hc の中の会話 (`HC_TERMINAL_ID` がある) は pjp-hc-hub、
  T3 Code の会話は pjp-t3-hub を使う。
---

# 集約ハブ (Orca) で会話する

Orca (git の worktree ごとに agent の端末を並べる desktop app) の会話の集約ハブは `~/o` (Windows は `%USERPROFILE%\o`)。herdr-app と
hc のハブ `~/h` とは別のハブで、Dev Tracker の Repositories の行も `~/o` に分ける。Orca が `~/o` を repo として登録し、会話ごとに
`~/orca/workspaces/o/…` に worktree を切る。repo を変える子は hc ではなく Orca の子 worktree (Orca の worktree の親子) で立てる。

ここには Orca の違いだけを書く。ほかは公開 dotfiles の skill `pjp-hc-hub` (と、skill の一覧にあれば足し分 `pjp-hc-hub-private`) の
SKILL.md を、次の読み替えで読む: `~/h` → `~/o`、herdr-app の worktree (`~/.herdr/worktrees/h/…`) → Orca の worktree
(`~/orca/workspaces/o/…`)、`pjp child new` の子 → Orca の子 worktree、「この端末」の行 → 「Orca の worktree」の行、panel (herdr-app の
mod) → cc-pages の会話のトップに出す panel (`references/panel.md`。cc-pages が無ければ返答の文)。

Orca の会話では、`pjp mark`・`pjp child` が hc の label・端末の代わりに Orca の CLI を打つ (`ORCA_WORKTREE_ID` があり
`HC_TERMINAL_ID` が無い会話で自動で切り替わる。`pjp child new --help` が Orca の形の説明を出す。`pjp mark --help`・
`pjp child --help` は herdr-app の形の説明)。道具に無い手 (mail を読む・返す、worktree の一覧) は `orca` を直に打つ。
`orca` は Orca が端末の PATH の頭に置く。Windows では `orca` (`orca.exe`) と打ち、`orca.cmd` は使わない (`orca.cmd` は
`orchestration send`・`reply` を断る)。答えを読むコマンドには `--json` を付ける。ここの形は Orca v1.4.304 の CLI のソースで確かめた
(pair したサーバーの子の手は、打って確かめた。`references/children.md` の末尾)。
Orca 同梱の skill は `orca skills get orca-cli`・`orca skills get orchestration` で読める。

## 1. 会話の始め

- 最初に `pjp hub hello` を打つ (AGENTS.md の入口で打っていれば打ち直さない)。Orca の形では「この端末」・label・panel・hc の
  machine の代わりに、次の行が出る
  - `Orca の worktree`: この会話の worktree の名前・branch・親と、この端末の handle (`この端末 term_…`。子に報告を送らせる宛先)
  - `Orca`: Orca の runtime が動いているか (`orca status --json`)
  - `Orca の repo の登録`: Orca のハブ `~/o` を Orca に登録しているか
- NG はユーザーに伝える。Orca の形で NG が出るのは、git・ハブ・`orca` (PATH) が無いときだけ
- `!!  ハブ: … は herdr-app と hc のハブ …` が出たら、Orca が `~/h` に切った worktree で会話している。ユーザーに伝え、Orca の
  ハブ `~/o` の worktree で会話を立て直してもらう (`~/h` は herdr-app と hc のハブ。T3 Code のハブは `~/t3-hub`)
- `Orca の repo の登録` の `!!` は行の文のとおり (6. の「Orca に登録する」)
- チケットは pjp-hc-hub の 1. のとおり、pjp-dev-tracker の「会話が始まったら」をハブの cwd のまま行う (`new` は今の branch を
  Branch に入れる。Repositories の行は `~/o`)
- **チケットを決めたらすぐ、この worktree の名前を Orca の画面に出す** (付け直す時は pjp-hc-hub の 1. の space の名前と同じ)。
  Orca の `orca worktree set --display-name` を `pjp mark` が打つ。対象は shell の cwd を囲む Orca の worktree (Orca の画面で
  開いているものではない):

  ```text
  pjp mark name 'TKT-n <短い説明>'
  ```

- **ユーザーに問いを出してターンを終えるときは**、Orca の画面に答え待ちを出す (`--comment '答え待ち: <要旨>'`)。答えを受けたら
  消す。チケットのあるハブでは pjp-dev-tracker の `wait` も打つ:

  ```text
  pjp mark asking '<問いの要旨>'
  pjp mark answered
  ```

- `pjp mark show` は Orca の worktree の名前・状態・コメントを出す。`pjp mark finished|unfinished` は 4. と pjp ticket が打つ
  (`--checkout <worktree の top>` でその path の Orca の worktree に効く)
- **最初の返答の前に panel を開く**: `pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'` (herdr-app のハブと同じ字面)。
  道具が初めの正本 (`<scratchpad>\hub-panel\panel.json`) を書き、cc-pages の会話のトップ (`/s/$CLAUDE_CODE_SESSION_ID/`) に出し、Orca の
  内部ブラウザのタブで端末の右に開いて控える。出た「panel: <URL>」を返答の 1 行目に書く。手順は `references/panel.md` の「開く」
- **毎ターン** (問い・状況・子の進み具合・比べる案・ユーザーにしてほしいことが変わったとき)、正本を書き直して
  `pjp hub panel push --scratchpad '<…>'` で出し、返答の文にも要点を書く (panel の問いを押しても答えはハブへ届かないので、問いは返答で聞く)。
  子の一覧と状態・子の PR (進み具合の木) は、正本に書いてよい (書かなければ、道具と Stop の hook が Orca の worktree から引いて足す)。書き方と、
  pjp-hc-hub の panel の手のうち使う所・使わない所は `references/panel.md`
- 道具が「panel は使わない」(cc-pages が無い・`panel` のサブコマンドが無い・session id が無い) と言ったら、panel を使わず、問い・状況・比べる案・
  ユーザーにしてほしいことを返答の文に書く。チケットに残す図は `pjp ticket figure`、動く説明は `pjp ticket html`
- 図やカバーのファイルは scratchpad に絶対パスで書く (ハブの中に書くと hook が止める)

## 2.〜3. 子を立てずに済むとき・repo の中を変えるとき

pjp-hc-hub の 2.・3. と同じ (読むだけなら子を立てない・repo の中を変えるなら直す repo ごとに子に任せる・方針の承認・effort・
`bundle`)。違いは子の立て方で、立てる・見る・問いに答える・merge の後の手を頼む手順は `references/children.md` を読む。

- 子を立てる前 (方針の承認を取る案を出す前も含む) に `pjp child rules` でハブ PC 上のローカルルール (`~/.config/pjp/hub.toml` の `[child]` と `~/.config/pjp/child-rules.md`) を読む (hc・Orca 共通で動く。既定の配り方と、手元と既定の両方が変わったときの手は pjp-hc-hub の 3. と同じ)
- 子は `pjp child new` で立てる (Orca の会話では、Orca の子 worktree と agent を `orca worktree create … --agent claude` で立てる。
  hc の子ではない)。別のマシンの子は pair したサーバー (Orca の environment。`--environment <名前>`) に立てる (SSH 先は控え)。
  子の worktree は Orca のサイドバーでこの会話の下に並ぶ。`pjp child ls`・`send`・`read` で見る・頼み足す・画面を読む。
  `restart`・`cleanup`・`report` は Orca の会話では使えない
- pair したサーバーに無い repo は、ユーザーに 1 回聞いてから clone して Orca に登録する (登録から子の起動まで人の手を通らないため)
- `pjp child new` は立てた直後に子へ dispatch の mail (件名 `<英字>: 報告の宛先`) を送り、子の handle・worktree id・mail の id を
  控える (`pjp child ls`)。子は報告と問いをその id への reply (`orca orchestration reply`) で返す (pair したサーバーの子からの
  `orca orchestration send` は届かない)。届くと Orca がこの会話の入力に知らせを打つので、`orca orchestration check`
  で読み、問いには reply で答える
- 子を立てることは、方針の承認のときに一緒に了解を取る

## 4. 会話の終わり

pjp-hc-hub の 4. と同じ (`pjp mark` が Orca の画面に出す)。子を立てたなら、merge と merge の後の手が済んだ子の worktree を先に閉じる
(5.)。会話の作業が済んだら、Orca の画面に済んだことを出す (子の PR が merge 待ち・閉じずにユーザーに聞いた子が残るなら、
子の名前・worktree・PR を返答に書いて残す):

```text
pjp mark finished
```

## 5. Orca の worktree を片付ける

ハブの worktree (`~/orca/workspaces/o/…`) と子の worktree は Orca が作り、Orca が持つ。消すのは Orca を通してだけ
(`git worktree remove`・worktree の片付けの道具を打たない)。

- **子の worktree はハブが閉じる。** 子の PR が merge され、merge の後の手 (子の「merge の後にすること」・子のチケットの sync・
  rollup) が済んだら、未 commit・未 push が無い・子のチケットが Done・長く動かす子でない・子の agent が動いていない、を確かめて
  `orca worktree rm … --delete-branch` で閉じる。どれか外れたら閉じずにユーザーに聞く。手順は `references/children.md` の 5.
- **ハブ自身の worktree は会話の中から消さない。** ユーザーが Orca の画面で消す (`orca worktree rm` は `active`・`current` を断る)

## 6. ハブを作る・新しくする

Windows の Orca のハブ `%USERPROFILE%\o` は、dotfiles の Windows の runner (手順 orca-hub。Orca と herdr-app のハブの両方を使う
ホスト) が公開の `pjp hub init --flavor orca` で作る (初回も更新も)。ほかの OS は、ハブにするマシンで打つ。

```text
pjp hub check --flavor orca                          書かずに雛形との差を見る (差があれば終了コード 1)
pjp hub init --flavor orca                           ~/o を作る・雛形との差だけを直す (打ち直してよい)
pjp hub init --flavor orca --dir '<一時ディレクトリ>'    雛形を試す
```

- 雛形は dotfiles の `nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/orca/` (AGENTS.md・hook・.gitignore)。CLAUDE.md は `~/h` と同じ。
  hook は guard と、Claude Code のターンの終わりに panel を出し直す Stop の `pjp mark hook stop` (答え待ちの印の hook は無い。
  panel を出していない会話・cc-pages が無いときは何もしない)。private な足し分の雛形の重ね (skillOverrides) は `~/h` と同じく重ねる
- `pjp.hub.skill` が `pjp-hc-hub` の `~/h` には `--flavor orca` を、`pjp-orca-hub` の `~/o` には `--flavor` なし (hc) を打っても、
  何も書かずに止まる (ほかの種類のハブ。正しい `--flavor` を添える)
- **Orca に登録する** (一度だけ): Windows は runner (手順 orca-hub) が `orca repo add` で登録する (Orca が止まっていれば
  `orca open` で起こす)。ほかの OS はユーザーが Orca の画面の Add Project で `~/o` を開くか、Orca の端末で
  `orca repo add --path '<~/o の絶対パス>' --json`。前に Orca に `~/h` を登録していたら、外す (hide) かはユーザーが決める

## 7. hook (`pjp hub guard`) に止められたら

pjp-hc-hub の 8. と同じ。Orca のハブでは、止めた文が「… はハブ (pjp-orca-hub) の中」「… pjp-orca-hub の手順で、その repo の子を
Orca の子 worktree で立てて任せる」になる。理由の文のとおり scratchpad に書くか、子に任せる。
