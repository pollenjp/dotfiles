# Orca の子 worktree を立てる・見る・問いに答える

repo を変える作業を、Orca の子 worktree の agent に任せる手順。直す repo ごとに 1 つ立て、PR まで進めさせる (merge はハブがユーザーに聞く)。
打つのは `pjp child` (Orca の会話では Orca の CLI を打つ)、道具に無い手だけ `orca` を直に打つ。

## 1. 立てる先を決める

- どのマシンに立てるかは、作業の向き (pjp-hc-child の `references/common.md` の「起動する」の「子のマシン」と同じ) とユーザーの指定で決める
- このマシンの repo: `orca repo list --json` の登録を見て `pjp child new --repo id:<repoId>` (`owner/repo` でもよい)。登録の無い repo は、
  ユーザーに Orca の画面の Add Project で足してもらう
- 別のマシン: pair したサーバー (Orca の environment) に立てる。SSH 先のまま立てる道は控え

### pair したサーバー

1. `orca host list --json` の kind `environment` の行から、environment の名前を選ぶ (無ければ下の「マシンを pair する」)
2. `orca repo list --environment <environment> --json` に直す repo があれば、`id` を控えて「3. 立てる」へ
3. 無ければ、そのマシンに clone して Orca に登録してよいかを、ユーザーに 1 回聞く (方針の承認と一緒でよい)
4. 良いと言われたら clone し (`<machine>` は同じマシンの hc の machine。無ければ clone をユーザーに頼む)、登録して答えの `id` を控える:

   ```text
   hc exec --on <machine> --timeout 300 --env <gh の資格情報の組>… -- ghq get <owner>/<repo>
   hc exec --on <machine> -- ghq list -p -e <owner>/<repo>
   orca repo add --environment <environment> --path <clone の絶対パス> --json
   ```

   - gh の資格情報の組 (`GIT_CONFIG_*`) は、pjp-hc-child の `references/delegate.md` を `GIT_CONFIG_COUNT` で引く
   <!-- @host: onePassword -->
   - SSH の中継を使うハブ (op-reason の SSH の理由の hook がある) では、hook が ssh の見える git (`git clone`・`git fetch` など。
     相手が HTTPS でも、`hc exec` に包んでも) を、理由 (`OPREASON_SSH_REASON`) を付けるまで止める (`ghq get` は止めない。op-reason
     0.11.0 の hook)。止められたら、何のために・どこへを 1 文の理由にして頭に付けて打ち直す (付け方は `op-reason --skill`)
   <!-- @end -->

#### マシンを pair する

- ユーザーに Orca の画面で、そのマシンの SSH 先を Orca のサーバー (managed Orca server) にしてもらう (手元の Orca がそのマシンに置く。
  dotfiles で入れる要は無い)
- pairing code (`orca environment add --pairing-code`) は資格情報なので、会話に貼らせず、コマンドラインにも書かない

### 控え: SSH 先

pair したサーバーを使えない・ユーザーが SSH 先を選んだときの道 (`pjp child new` には無い)。`orca host list --json` の kind `ssh` の行の名前か
`ssh:<target-id>` を `--host` に渡して、CLI で立てる (`--repo` とは組めない)。立てた後は、下の「道具の外で立てた子」のとおり報告の宛先を送る:

```text
orca worktree create --name <短い名前> --project <projectId か名前> --host <host> --parent-worktree active --agent <claude|antigravity|codex> --prompt '<依頼文>' --json
```

SSH 先に無い repo は、clone してからユーザーに Orca の画面で project にしてもらう (画面の手が確認を兼ねるので、「pair したサーバー」の 3. の
問いは要らない)。ハブからは登録しない。

## 2. 依頼文を書く

依頼文は scratchpad に書く。中身は pjp-hc-child の `references/common.md` の「依頼の雛形」で、hc だけの行を直す: 「hc の端末 (この端末の hc の
親) にいる指揮役」は「Orca のハブの会話の指揮役」に、`pjp child report` (Orca では使えない) の行は下の「報告の仕方」に、worktree のパスの行は
「この worktree」にする。pair したサーバーの子と SSH 先の子はハブのファイルを読めないので、資料は依頼文に書き写すか、子の repo から読める所を
指す。Orca の子への足し分:

- 報告の仕方: 「立てた直後に、ハブがこの端末へ dispatch の mail (件名 `<英字>: 報告の宛先`) を送る。Orca が知らせを打つので
  `orca orchestration check --json` で読み、その message の id に `orca orchestration reply --id <id> --body-file <ファイル> --json` で返す
  (ファイルは scratchpad に書く)。終わった・止まった・PR を出したときも同じ id に reply する。ユーザーに決めてもらうことが出たら、質問と
  選択肢を reply で送ってターンを終え、届いた答えに従う」(子からハブへの `orca orchestration send` は、pair したサーバーの子からは届かない)
- 子も `pjp mark name`・`pjp mark asking`・`pjp mark answered` で、worktree の名前と状態を Orca の画面に出す
- 子に `pjp child` は打たせない (孫を立てない)
- 長く動かす子 (PR の後も動かし続ける子) には、worktree の名前を `常駐` を含む形 (`pjp mark name 'TKT-n 常駐 <一言>'`) にさせる (ハブはこの子の worktree を閉じない)
- `agy`・`codex` の子には、hc の子に付く git の env (無署名・GitHub の HTTPS) が付かない。commit は `git -c commit.gpgsign=false commit …`、
  GitHub へ出る git は pjp-hc-child の `references/delegate.md` の「子のマシンで GitHub へ出る git」の組を付けて打つ

## 3. 立てる

立てる前に `pjp child rules` を読む (未確認の本文があると、`pjp child new` が全文を出して 1 回止める)。

```text
pjp child new --label '<repo>: <一言>' --brief <依頼のファイル> --repo id:<repoId> [--environment <environment>]
              --level <L1〜L4> [--cli claude|agy|codex] [--no-effort-cap]
```

- `--environment` を付けると pair したサーバーに、付けなければこのマシンに立つ。`--cli` を省くと `hub.toml` の `[child].default_cli`、無ければ
  この会話と同じ CLI。`--pack`・`--account` は無い
- 子の worktree はこの会話の worktree の子になり (サイドバーで下に並ぶ)、表示名は `<英字>: <label>`。`--name` を省くと `child-<英字>`、切る元は `--base`
- 強さは `--level` で渡す (決め方は pjp-hc-child の `references/common.md` の「effort を選ぶ」)。ユーザーが生の値を名指ししたときだけ、代わりに
  `--model <id>` と `--effort <値>` を組で渡す。Orca が `agy` に受けるのは `high` まで (`xhigh` は、名前が `-xhigh` で終わる model と組めば通り、
  ほかは `high` に丸める)
- 依頼文が子の最初の発言になる。立てた直後に、道具が報告の宛先の dispatch を子へ送り、その id を控える (`pjp child ls`)
- 出力の `依頼: journaled` か `handed-to-terminal` なら、依頼文が届いた
- worktree を作る前に止まった (`child-rules.md` の確認・依頼文が長い) なら、直してそのまま打ち直してよい。立てる途中で落ちたら
  `pjp child new` を打ち直さない (二重に立つ。`pjp child ls` に失敗の行が残る)。答えの文 (`--retry-launch`・`--retry-request` の
  案内) のとおりに `orca worktree create` を打ち、下のとおり報告の宛先を送る

### 道具の外で立てた子 (SSH 先・打ち直した・handle が答えに無い)

道具の控えに handle が無いので、`pjp child send`・`read` は使えない。子の handle は、`orca worktree create` の答えの
`result.launch.outcome.handle` か `result.agentTerminalHandle`、どちらも無ければ
`orca terminal list --worktree id:<worktree の id> --json` の `terminals[].handle` から引いて控え、報告の宛先を送る (送らないと、子は依頼文
どおりに待って報告できない)。`<英字>` は道具が振らないので、ほかの子と重ならない短い名前にする:

```text
orca orchestration send --to <子の handle> --type dispatch --subject '<英字>: 報告の宛先' --body-file <ファイル> --json
```

- 本文には、報告・問い・PR を出した知らせをこの mail の id に reply で返すよう書く。pair したサーバーの子には `--on <environment>` を足す
- 頼み足すのも同じ `send` (件名 `<英字>: 頼み足し`)、画面は `orca terminal read --terminal <子の handle> --screen`

## 4. 見る・問いに答える

- 子の報告と問いは、dispatch の id への reply として届く。Orca の知らせが打たれたら `orca orchestration check --json` で読む (読んだ mail は
  次から出ない)
- 問いには、答えを scratchpad のファイルに書いて `orca orchestration reply --id <message_id> --body-file <ファイル> --json` (pair したサーバーの
  子にも flag なしで届く)。ユーザーに聞くことなら、聞いてから返す
- 頼み足す・merge の後の手を頼むのは `pjp child send <英字> --file <ファイル>`。子の画面に文を打って (`orca terminal send`) 指示しない
- 画面は `pjp child read <英字>`、進み具合は `orca worktree ps --json`、止まるまで待つなら `orca terminal wait --terminal <子の handle> --for tui-idle
  --timeout-ms <ミリ秒> --json`。pair したサーバーの子では、`orca worktree`・`orca terminal` に `--environment <environment>` を付ける (付けないと出ない・
  断られる。`orchestration` の `send` は `--on <environment>`、`reply` は flag なし。`pjp child` には付けない)
- SSH 先の子は、つなぎ方によっては mail を読めない。そのときは、子の問いにユーザーが子の画面で答える

## 5. 終わったら

- merge してよいかはユーザーに聞く。release の要る repo の PR なら、release するかも 1 つの問いで聞く (選択肢は pjp-hc-hub の
  `references/panel-steps.md` の「merge と release を 1 つの問いで聞く」。返答の文に並べる)
- merge されたら、「merge の後にすること」のうち子がするものを 4. の send で頼み、ユーザーがするものは伝える
- Dev Tracker のあるハブでは、子のチケットを `sync` で閉じ、ハブのチケットに `rollup` する
- どれも済んだら、ハブが子の worktree を閉じる (役目を終えた子の worktree を残さない)

### 子の worktree を閉じる

子ごとに次を全部確かめ、1 つでも外れたら閉じずに、外れたものと worktree をユーザーに見せて聞く。

| 確かめること | 見る手 | 通る形 |
| --- | --- | --- |
| 未 commit・未 push が無い | `git -C <子の worktree> status --short --branch` (pair したサーバーの子は `hc exec --on <machine> --` を頭に) | 1 行目 (`## …`) だけで `[ahead N]` が無い。`[gone]` (merge の後に remote の branch が消えた) は通る。`## HEAD (no branch)` は、merge の後の手で `origin/main` に detach したときだけ通る。upstream の無い branch は外れ |
| 子のチケットが Done (Dev Tracker のあるハブ) | `pjp ticket show TKT-m` | Status が Done |
| 長く動かす子でない | `orca worktree list [--environment <environment>] --json` の `displayName` と、依頼文 | 名前に `常駐` が無く、依頼文でも動かし続けるとしていない |
| 子の agent が動いていない | `orca worktree ps [--environment <environment>] --json` の `agents[].state` | どれも `working` でない (agent が無い・落ちたのも通る) |

```text
orca worktree list [--environment <environment>] --json
orca worktree rm --worktree id:<repoId>::<path> [--environment <environment>] --delete-branch --json
```

- `--worktree` には一覧の `worktrees[].id` を `id:` を付けて渡す。`result.removed: true` なら閉じた (端末もフォルダも消える)。merge を証明できない
  branch は残り、答えの `preservedBranch` に出る。返答に書き、`git branch -D` では消さない (答えに branch のことが無くても消えていることがある。
  `git branch --list <branch>` で見る)
- 長く動かす子は、ユーザーが止めると言うまで閉じない。止めると言われたら、ほかの確かめを通して閉じる。ハブ自身の worktree は閉じない
