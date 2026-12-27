---
name: pjp-orca-hub
description: >-
  Orca の端末の中の会話 (`ORCA_WORKTREE_ID` があり `HC_TERMINAL_ID` が無い) で、Orca のハブ (`~/o`。Windows は `%USERPROFILE%\o`) か
  その worktree にいるときに、最初に読む。`pjp hub hello` の Orca の行が NG や !! を出した・repo を変える子を Orca の子 worktree で
  立てる・見る・答える・片付ける・子の報告 (Orca の mail) が届いた・Write / Edit が hook (`pjp hub guard`) に止められた・ハブを作る
  (`pjp hub init --flavor orca`)・panel (cc-pages を Orca の内部ブラウザで開く) を開く・書く・出せないときも読む。`HC_TERMINAL_ID` の
  ある会話は pjp-hc-hub、T3 Code の会話は pjp-t3-hub
---

# 集約ハブ (Orca) で会話する

Orca (git の worktree ごとに agent の端末を並べる desktop app) の会話の集約ハブは `~/o` (Windows は `%USERPROFILE%\o`。Dev Tracker の
Repositories の行も `~/o`)。会話ごとに `~/orca/workspaces/o/…` に worktree を切り、repo を変える子は Orca の子 worktree で立てる。

ここには Orca の違いだけを書く。ほかは skill `pjp-hc-hub` (と、一覧にあれば `pjp-hc-hub-private`) を、次の読み替えで読む: `~/h` → `~/o`、
herdr-app の worktree → Orca の worktree、`pjp child new` の子 → Orca の子 worktree、「この端末」の行 → 「Orca の worktree」の行、panel
(herdr-app の mod) → cc-pages の会話のトップに出す panel (`references/panel.md`。cc-pages が無ければ返答の文)。

`pjp mark`・`pjp child` は、Orca の会話では Orca の CLI を打つ (Orca の形の説明は `pjp child new --help` と `pjp mark --help` の終わり。
`pjp child --help` は herdr-app の形)。道具に無い手 (mail を読む・返す、
worktree の一覧) は `orca` を直に打つ (Windows は `orca` = `orca.exe`。`orca.cmd` は使わない)。答えを読むコマンドには `--json` を付ける。Orca 同梱の
skill は `orca skills get orca-cli`・`orca skills get orchestration`。

## 1. 会話の始め

- 最初に `pjp hub hello` を打つ (AGENTS.md の入口で打っていれば打ち直さない)。次の行を見る。NG はユーザーに伝え、`Orca の repo の登録` の `!!` は
  行の文のとおり (6. の「Orca に登録する」):
  - `Orca の worktree`: この会話の worktree の名前・branch・親と、この端末の handle (`term_…`。子に報告を送らせる宛先)
  - `Orca`・`Orca の repo の登録`: Orca の runtime が動いているか、ハブ `~/o` を登録しているか
- `!!  ハブ: … は herdr-app と hc のハブ …` が出たら、Orca が `~/h` に切った worktree で会話している。ユーザーに伝え、`~/o` の worktree で会話を
  立て直してもらう (前に Orca に登録した `~/h` を外すかは、ユーザーが決める)
- チケットは足し分 (`pjp-hc-hub-private`) の 1. のとおり、pjp-dev-tracker の「会話が始まったら」をハブの cwd のまま行う (Repositories の行は
  `~/o`)
- **チケットを決めたらすぐ、この worktree の名前を Orca の画面に出す** (付け直す時も pjp-hc-hub の 1. と同じ。cwd を囲む Orca の worktree に
  効く): `pjp mark name 'TKT-n <短い説明>'`
- **ユーザーに問いを出してターンを終えるときは** `pjp mark asking '<問いの要旨>'` (画面に「答え待ち: …」が出る)、答えを受けたら
  `pjp mark answered` を打つ。チケットのあるハブでは pjp-dev-tracker の `wait` も
- **最初の返答の前に panel を開く**: `pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'` (Orca の内部ブラウザのタブで端末の右に
  開く)。出た「panel: <URL>」を返答の 1 行目に書く。手順は `references/panel.md` の「開く」
- **問い・状況・子の進み具合・比べる案・ユーザーにしてほしいことが変わったターンは**、正本を書き直して
  `pjp hub panel push --scratchpad '<…>'` で出し、返答の文にも要点を書く (panel の問いを押しても答えは届かないので、問いは返答で聞く)。書き方は
  `references/panel.md`
- 道具が「panel は使わない」と言ったら、返答の文に書く。チケットに残す図は `pjp ticket figure`、動く説明は `pjp ticket html`
- 図やカバーのファイルは scratchpad に絶対パスで書く

## 2.〜3. 子を立てずに済むとき・repo の中を変えるとき

pjp-hc-hub の 2.・3. と同じ (読むだけなら子を立てない・repo の中を変えるなら直す repo ごとに子に任せる・方針の承認・`bundle`)。方針の案を
出す前に `pjp child rules` を読み、CLI・性能レベルに対応する model と effort を選ぶ (`pjp-hc-child` の `references/common.md` の「起動する」の 1. と
「effort を選ぶ」)。違いは子の立て方で、立てる・見る・問いに答える・片付ける手順は `references/children.md` を読む。

- 子は `pjp child new` で立てる (Orca の子 worktree と agent。CLI は `--cli claude|agy|codex` で、省くとこの会話と同じ。別のマシンは pair した
  サーバーに `--environment <名前>`)。見る・頼み足すのは `pjp child ls`・`send`・`read` (`restart`・`cleanup`・`report` は使えない)
- pair したサーバーに無い repo は、ユーザーに 1 回聞いてから clone して Orca に登録する (登録から子の起動まで人の手を通らないため)
- 子の報告と問いは Orca の mail で届く。知らせが打たれたら `orca orchestration check --json` で読み、問いには reply で答える
- 子を立てることは、方針の承認のときに一緒に了解を取る

## 4. 会話の終わり

pjp-hc-hub の 4. と同じ (`pjp mark` が Orca の画面に出す)。子を立てたなら、merge と merge の後の手が済んだ子の worktree を先に閉じる (5.)。
残る子 (merge 待ち・閉じずにユーザーに聞いた) は、名前・worktree・PR を返答に書く。済んだら `pjp mark finished` (外すのは `unfinished`、
今の名前と状態は `pjp mark show`)。

## 5. Orca の worktree を片付ける

Orca の worktree は Orca を通してだけ消す (`git worktree remove`・worktree の片付けの道具を打たない)。

- **子の worktree はハブが閉じる。** PR が merge され、merge の後の手 (子の「merge の後にすること」・子のチケットの sync・rollup) が済んだら、
  `references/children.md` の 5. の確かめを通して `orca worktree rm … --delete-branch`。どれか外れたら閉じずにユーザーに聞く
- **ハブ自身の worktree は会話の中から消さない** (ユーザーが Orca の画面で消す)

## 6. ハブを作る・新しくする

Windows の `%USERPROFILE%\o` は、dotfiles の Windows の runner (手順 orca-hub) が `pjp hub init --flavor orca` で作り・直す。ほかの OS は、ハブに
するマシンで打つ (`check --flavor orca` は差を見るだけ、`--dir '<一時ディレクトリ>'` は雛形を試す)。

- 雛形は dotfiles の `nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/orca/`。hook は、どの CLI も guard・発言時の `pjp mq` 未読差し込み (`prompt`)・
  ターンの終わりの panel 出し直し (`stop`) (Codex CLI の hook は、足した・変わったときに `/hooks` で信頼すると動く)。`~/h` に `--flavor orca`、`~/o` に
  `--flavor` なしを打つと、何も書かずに止まる
- **Orca に登録する** (一度だけ): Windows は runner が登録する。ほかの OS はユーザーが Orca の画面の Add Project で `~/o` を開くか、Orca の端末で
  `orca repo add --path '<~/o の絶対パス>' --json`

## 7. hook (`pjp hub guard`) に止められたら

pjp-hc-hub の 8. と同じ (止めた文は「… はハブ (pjp-orca-hub) の中」など)。scratchpad に書くか、子に任せる。
