# Orca の子 worktree を立てる・見る・問いに答える

Orca のハブの会話 (pjp-orca-hub) が、repo を変える作業を Orca の子 worktree の agent に任せる手順。子は pjp-hc-hub の 3. の子と同じく、
直す repo ごとに 1 つ立て、PR まで進めさせる (merge はハブがユーザーに聞く)。Orca の CLI の打ち方は SKILL.md の頭のとおり (`orca`・
`--json`)。

## 1. 立てる先を決める

- `orca repo list --json` で、直す repo が Orca に登録されているかと、どのマシンのものかを見る (`result.repos[]` の `id`・`path`・
  `displayName`。SSH 先の repo は `connectionId` がある)
- このマシンの repo: `--repo id:<repoId>` で立てる
- SSH 先 (Linux など) の repo: `orca host list --json` で SSH の target の名前を見て、`--project <projectId か名前> --host <host>` で立てる
  (`--repo` と `--host` は組めない。CLI が断る)。`--host` は `local`・`ssh:<target-id>`・`orca host list` に出る名前
- 登録の無い repo・SSH 先にまだ無い repo は、ユーザーに Orca の画面で用意してもらう (SSH 先は、そのマシンで clone してから、その
  フォルダを Orca の画面で project にする。CLI の `orca project setup-clone`・`setup-existing-folder` は SSH 先を断る)。ハブからは足さない
- どのマシンに立てるかは、herdr-app のハブと同じく、作業の向き (WSL でしか動かない・Linux の道具が要る) とユーザーの指定で決める

## 2. 依頼文を書く

依頼文は scratchpad に書く (pjp-hc-child の依頼文と同じ中身: 背景・やること・進め方・しないこと・終わったら)。Orca の子への足し分:

- 報告の宛先: このハブの端末の handle (`pjp hub hello` の「Orca の worktree」の行の `この端末 term_…`。env の `ORCA_TERMINAL_HANDLE`)
- 報告の仕方: 「終わった・止まった・PR を出したら、報告を scratchpad のファイルに書き、
  `orca orchestration send --to <handle> --type status --subject '<ID>: <要旨>' --body-file <ファイル> --json` で送る。ユーザーに
  決めてもらうことが出たら `--type question` で送ってターンを終え、届いた答え (Orca がこの端末に知らせを打つ) に従う」
- 子も自分の worktree の名前と状態を Orca の画面に出す (`orca worktree set --worktree active --display-name …`・`--comment …`)
- 子に `pjp child`・`pjp mark` を打たせない (子の端末にも `HC_TERMINAL_ID` が無い)

## 3. 立てる

```text
orca worktree create --name <短い名前> --repo id:<repoId> --parent-worktree active --agent claude --prompt '<依頼文>' --json
orca worktree create --name <短い名前> --project <project> --host <host> --parent-worktree active --agent claude --prompt '<依頼文>' --json
```

- `--parent-worktree active` で、子の worktree をこの会話の worktree の子にする (Orca のサイドバーで親の下に並ぶ)
- `--prompt` が子の最初の発言になる。このマシンの子には、依頼文のファイルを読ませる 1 行 (`'<依頼文の絶対パス> を読んで、その
  とおりに進める'`) を渡す。SSH 先の子は、そのファイルを読めないので依頼文の中身を渡す (PowerShell 7.3 以降では
  `--prompt (Get-Content -Raw -LiteralPath '<依頼文>')`)
- effort は `--model <model の id> --effort <low|medium|high|xhigh|max>` で渡す (`--effort` は `--model` と組む。決め方は
  pjp-hc-hub の 3.)
- 答えの `result.worktree.id` (子の worktree) と、`result.launch.outcome.handle` (子の agent の handle。古い Orca は
  `result.agentTerminalHandle`) を控える。`result.launch.prompt.outcome` が `journaled` か `handed-to-terminal` なら依頼文が届いた
- 落ちたら打ち直さない (二重に立つ)。答えの文 (`--retry-launch`・`--retry-request` の案内) のとおりにする

## 4. 見る・問いに答える

- 子の報告と問いは Orca の mail で届く。Orca がこの会話の入力に知らせ (`orca orchestration check …` を打つよう書いた文) を打つので、
  そのコマンドで読む。読んだ mail は既読になり、次の check には出ない
- 問い (`--type question`) には、答えを scratchpad のファイルに書いて `orca orchestration reply --id <message_id> --body-file <ファイル> --json`
  で返す。ユーザーに聞くことなら、ユーザーに聞いてから返す
- 子に頼み足す・merge の後の手を頼むときは `orca orchestration send --to <子の handle> --type dispatch --subject '<要旨>' --body-file <ファイル> --json`
- 進み具合は `orca worktree ps --json` (worktree ごとの agent の、最後に頼まれたことと最後に言ったこと) で見る。画面を見るなら
  `orca terminal read --terminal <子の handle> --screen --json`。子が止まるまで待つなら
  `orca terminal wait --terminal <子の handle> --for tui-idle --timeout-ms <ミリ秒> --json` (いつも `--timeout-ms` を付ける)
- 子の画面に文を打って (`orca terminal send`) 指示しない。指示と答えは mail で送る
- SSH 先の子は、Orca の SSH のつなぎ方によっては mail を読めない (Orca の古い SSH relay は、Task を受けた端末だけが check できる)。
  そのときは、子の問いにユーザーが子の画面で答える

## 5. 終わったら

- 子の PR を merge してよいかはユーザーに聞く。merge されたら、子の報告の「merge の後にすること」のうち子がするものを 4. の send で頼み、
  ユーザーが手元でするものはユーザーに伝える
- 子の worktree は消さない (SKILL.md の 5.)。済んだら、Orca の画面でユーザーが消す

ここの子の立て方 (`worktree create` の子に報告を mail で送らせる形) は、Orca v1.4.304 の CLI のソースから決めた。Windows の Orca と
SSH 先で 1 度ずつ通して確かめたら、ずれをここに書き足す。
