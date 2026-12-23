# Orca の子 worktree を立てる・見る・問いに答える

Orca のハブの会話 (pjp-orca-hub) が、repo を変える作業を Orca の子 worktree の agent に任せる手順。子は pjp-hc-hub の 3. の子と同じく、
直す repo ごとに 1 つ立て、PR まで進めさせる (merge はハブがユーザーに聞く)。立てる・並べる・頼み足す・画面を読むは `pjp child`
(Orca の会話では Orca の CLI を打つ) が持つ。道具に無い手 (mail を読む・返す、worktree の一覧) は `orca` を直に打つ
(SKILL.md の頭のとおり。`--json`)。

## 1. 立てる先を決める

- どのマシンに立てるかは、herdr-app のハブと同じく、作業の向き (WSL でしか動かない・Linux の道具が要る) とユーザーの指定で決める
- このマシンの repo: `orca repo list --json` (`result.repos[]` の `id`・`path`・`displayName`) で登録を見て、`pjp child new --repo
  id:<repoId>` (`owner/repo` でも、登録の `gitRemoteIdentity` から引く) で立てる。登録の無い repo は、ユーザーに Orca の画面の
  Add Project で足してもらう
- 別のマシン (Linux など) には、pair したサーバー (Orca の environment) に立てる (下の「pair したサーバー」)。SSH 先のまま立てる道は
  控え (下の「控え: SSH 先」)

### pair したサーバー

1. `orca host list --json` の kind `environment` の行から、立てるマシンの environment の名前を選ぶ (以下の `<environment>`。
   `--environment <名前>` で指す)。行が無ければ下の「マシンを pair する」
2. `orca repo list --environment <environment> --json` で、そのサーバーの Orca に直す repo があるかを見る。あれば `id` を控え、
   「3. 立てる」の 2 行目で立てる
3. 無ければ、そのマシンに clone して Orca に登録してよいかを、ユーザーに 1 回聞く。pair したサーバーでは登録から子の起動まで人の手を
   通らないので、SSH 先で画面から登録する手が兼ねていた確認の代わりにする。方針の承認と一緒に聞いてよい (答え待ちの印は SKILL.md の 1.)
4. 良いと言われたら、そのマシンに clone する (`ghq get` は clone があれば何もしない)。`<machine>` は environment と同じマシンの
   hc の machine (`hc machine ls`。無ければ clone をユーザーに頼む):

   ```text
   hc exec --on <machine> --timeout 300 --env <gh の資格情報の組>… -- ghq get <owner>/<repo>
   hc exec --on <machine> -- ghq list -p -e <owner>/<repo>           clone の絶対パスを出す
   ```

   - gh の資格情報の組 (`GIT_CONFIG_*` の env。1 つずつ `--env` で渡す) は、pjp-hc-hub の 2. の「`hc exec`・`hc run --on` で打つ git」
     のとおり。clone は時間がかかるので、`--timeout` を延ばす
   <!-- @host: onePassword -->
   - SSH の中継を使うハブ (op-reason の SSH の理由の hook がある) では、hook が ssh の見える git (`git clone`・`git fetch` など。
     相手が HTTPS でも、`hc exec` に包んでも) を、理由 (`OPREASON_SSH_REASON`) を付けるまで止める (`ghq get` は止めない。op-reason
     0.11.0 の hook)。止められたら、何のために・どこへを 1 文の理由にして頭に付けて打ち直す (付け方は `op-reason --skill`)
   <!-- @end -->
5. 登録して、答えの repo の `id` を控える (2. の一覧でも引ける):

   ```text
   orca repo add --environment <environment> --path <4. の絶対パス> --json
   ```

#### マシンを pair する

- pair したサーバーの無いマシンは、ユーザーに Orca の画面で、そのマシンの SSH 先を Orca のサーバー (managed Orca server) にして
  もらう。手元の Orca が SSH でそのマシンの `~/.orca-remote/` に Orca のサーバー (orcad) を置いて pair し、environment ができる
  (dotfiles でそのマシンに Orca を入れる要は無い)
- pairing code (`orca environment add --pairing-code`) でも pair できるが、code は資格情報 (持つ人は、そのサーバーの Orca を手元から
  操れる)。会話に貼らせず、コマンドラインにも書かない。pair した後は、保存した environment の名前で指す

### 控え: SSH 先

pair したサーバーを使えない・ユーザーが SSH 先を選んだときの道。

- `orca host list --json` の kind `ssh` の行 (SSH の target) の名前か `ssh:<target-id>` を `--host` に渡し、`--project <projectId か
  名前>` と組んで立てる (`--repo` と `--host` は組めない。CLI が断る)
- SSH 先に無い repo は、「pair したサーバー」の 4. と同じく clone してから、ユーザーに Orca の画面でそのフォルダを project にして
  もらう (画面の手が確認を兼ねるので、その 3. の問いは要らない)。CLI の `orca project setup-clone`・`setup-existing-folder` は SSH 先を断る (SSH の接続は desktop の画面が
  持つ)。ハブからは登録しない

## 2. 依頼文を書く

依頼文は scratchpad に書く (pjp-hc-child の依頼文と同じ中身: 背景・やること・進め方・しないこと・終わったら)。Orca の子への足し分:

- 報告の仕方: 「立てた直後に、ハブがこの端末へ dispatch の mail (件名 `<英字>: 報告の宛先`) を送る。Orca が知らせを打つので
  `orca orchestration check --json` で読み、その message の id に `orca orchestration reply --id <id> --body-file <ファイル> --json` で
  返す (ファイルは scratchpad に書く)。終わった・止まった・PR を出したときも同じ id に reply する。ユーザーに決めてもらうことが
  出たら、質問と選択肢を reply で送ってターンを終え、届いた答え (Orca がこの端末に知らせを打つ) に従う」。子からハブの handle への
  `orca orchestration send` は、pair したサーバーの子からは届かない (4.)
- 子も自分の worktree の名前と状態を Orca の画面に出す (`pjp mark name`・`pjp mark asking`・`pjp mark answered`。Orca の
  worktree の `--display-name`・`--comment` に効く)
- 子に `pjp child` は打たせない (孫を立てない。子に頼み足すのはハブ)
- 長く動かす子 (ライブデモのように、PR の後も動かし続ける子) には、worktree の名前を `常駐` を含む形
  (`pjp mark name 'TKT-n 常駐 <一言>'`) にさせる。ハブはこの印のある子の worktree を閉じない (5.)

## 3. 立てる

立てる前に `pjp child rules` でハブ PC 上のローカルルール (`~/.config/pjp/hub.toml` の `[child]` と `~/.config/pjp/child-rules.md`) を確認する。`child-rules.md` に有効な本文があれば、未確認・更新時の `pjp child new` は worktree を作らずに最新全文を出して 1 回止まる (鮮度ガード)。

```text
pjp child new --label '<repo>: <一言>' --brief <依頼のファイル> --repo id:<repoId> [--model <model の id>] [--effort <level>] [--no-effort-cap]
pjp child new --label … --brief … --repo id:<repoId> --environment <environment> [--model …] [--effort …] [--no-effort-cap]
pjp child new --label … --brief … --chrome [--repo id:<repoId>]
```

- 1 行目はこのマシン、2 行目は pair したサーバー、3 行目は Claude in Chrome を使う子。道具が打つ Orca の CLI は次のとおり
  (SSH 先の子 `--host`・`--project` は道具に無い。控えの手は下に残す):

  ```text
  orca worktree create --name <英字から決めた名前> --repo id:<repoId> --parent-worktree active --agent claude --prompt '<依頼>' --json
  orca worktree create --environment <environment> --name … --repo id:<repoId> --parent-environment local --parent-worktree identity:<この会話の identity> --agent claude --prompt '<依頼>' --json
  orca worktree create --name <短い名前> --project <project> --host <host> --parent-worktree active --agent claude --prompt '<依頼文>' --json
  ```

- `--parent-worktree` で、子の worktree をこの会話の worktree の子にする (Orca のサイドバーで親の下に並ぶ)。`--name` を省くと
  `child-<英字>`。子の worktree の表示名は `<英字>: <label>` になる。`--base` は `--base-branch`
- pair したサーバーの子の親は、`--parent-environment local` と、この会話の worktree の identity (`orca worktree current --json` の
  `result.worktree.identity.key`。`wt2:local:<instanceId>` の形。道具が読む) で指す。`worktree:<repoId>::<path>` の形は
  `LINEAGE_PARENT_NOT_FOUND` で断られる。答えに `crossStoreLineage` (親はこの会話の worktree) が付けば、親子が付いた。サイドバーでは、
  この会話の worktree のカードの子の折りたたみの下に入れ子で並び、子の行にそのサーバーの名前のバッジと branch が出る (CLI の
  `worktree ps` は 4. のとおり `--environment` が要る)
- `--brief` の依頼文が子の最初の発言になる。このマシンの子には、依頼文のファイルを読ませる 1 行 (`'<依頼文の絶対パス> を読んで、その
  とおりに進める'`) を渡し、pair したサーバーの子は、そのファイルを読めないので依頼文の中身を渡す (道具が分ける。長すぎれば断る)
- effort は `--model <model の id> --effort <low|medium|high|xhigh|max>` で渡す (`--effort` は `--model` または `hub.toml` の `[child.claude].model` と組む。`hub.toml` の `[child]` / `[child.claude]` の `default_effort`・`max_effort` (`--no-effort-cap` で外せる) も効く。決め方は pjp-hc-hub の 3.)
- `--chrome`: Orca の CLI には claude に `--chrome` を渡す口が無いので、agent なしで worktree を作り (`--agent`・`--prompt` なし)、
  `orca terminal create --command` で `claude --chrome` を起こす。起動の行に Orca が `--plugin-dir` (orca-agent-view) を足し、新しい
  worktree の信頼の確認が出る (子の画面で答える。`pjp child read <英字>` で見る)。ブラウザだけの子 (repo を変えない) は `--repo` を
  省き、この会話 (ハブ) の repo から切る。このマシンの子だけ (`--environment` とは組めない)
- 道具は答えの `result.worktree.id` (子の worktree) と、`result.launch.outcome.handle` (子の agent の handle。古い Orca は
  `result.agentTerminalHandle`。`--chrome` は `terminal create` の handle) を控え、`result.launch.prompt.outcome` (`journaled` か
  `handed-to-terminal` なら依頼文が届いた) を出す。pair したサーバーの子の handle は、そのサーバーの Orca のもの (4. の `--environment`)
- pair したサーバーの Orca は、子の worktree を作る前に、その clone で origin の base の branch を fetch する (子は origin の最新に
  載る。clone の checkout は古いまま)
- 落ちたら打ち直さない (二重に立つ。`pjp child ls` に失敗の行が残る)。答えの文 (`--retry-launch`・`--retry-request` の案内) のとおりに
  `orca worktree create` を打ち直す
- 立てた直後に、道具が報告の宛先の dispatch を子の handle へ送る (件名 `<英字>: 報告の宛先`。pair したサーバーの子には `--on
  <environment>`)。本文には、報告・問い・PR を出した知らせをこの mail の id に reply で返すよう書いてある。mail の id は控えに残り、
  `pjp child ls` に出る:

  ```text
  orca orchestration send --to <子の handle> --type dispatch --subject '<英字>: 報告の宛先' --body-file <ファイル> --json
  ```


## 4. 見る・問いに答える

- 子の報告と問いは、dispatch の id への reply として届く (同じ id に何度 reply しても届く)。Orca がこの会話の入力に知らせ
  (`orca orchestration check …` を打つよう書いた文) を打つので、`orca orchestration check --json` で読む。読んだ mail は既読になり、
  次の check には出ない。pair したサーバーの子の mail の `from` は `<子の handle> on <マシン>`
- pair したサーバーの子がハブの handle へ `orca orchestration send` を打つと、`terminal_not_found` で届かない (向こうの Orca はハブの
  handle を知らない)。reply は、flag なしで送り元のサーバーへ戻る
- 問いには、答えを scratchpad のファイルに書いて `orca orchestration reply --id <message_id> --body-file <ファイル> --json` で返す
  (pair したサーバーの子にも flag なしで届く)。ユーザーに聞くことなら、ユーザーに聞いてから返す
- 子に頼み足す・merge の後の手を頼むときは `pjp child send <英字> --file <ファイル>` (文を渡してもよい)。件名 `<英字>: 頼み足し` の
  dispatch の mail (`orca orchestration send --to <子の handle> --type dispatch …`。pair したサーバーの子には `--on <environment>`
  が付く) になる
- 進み具合は `orca worktree ps --json` (worktree ごとの agent の、最後に頼まれたことと最後に言ったこと) で見る。画面を見るなら
  `pjp child read <英字>` (`orca terminal read --terminal <子の handle> --screen`)。子が止まるまで待つなら
  `orca terminal wait --terminal <子の handle> --for tui-idle --timeout-ms <ミリ秒> --json` (いつも `--timeout-ms` を付ける)
- pair したサーバーの子は、どれにも `--environment <environment>` を付ける。付けないと `worktree ps` には出ず (答えの
  `hostScope.omittedHostSelectors` にそのサーバーが出る)、`terminal` は `terminal_handle_stale` で断られる
- 子の画面に文を打って (`orca terminal send`) 指示しない。指示と答えは mail で送る
- SSH 先の子は、Orca の SSH のつなぎ方によっては mail を読めない (Orca の古い SSH relay は、Task を受けた端末だけが check できる)。
  そのときは、子の問いにユーザーが子の画面で答える

## 5. 終わったら

- 子の PR を merge してよいかはユーザーに聞く。merge されたら、子の報告の「merge の後にすること」のうち子がするものを 4. の send で頼み、
  ユーザーが手元でするものはユーザーに伝える
- Dev Tracker のあるハブでは、子のチケットを `sync` で閉じ、ハブのチケットに `rollup` する (pjp-hc-hub の足し分のとおり)
- 子の「merge の後にすること」(子がするもの) の報告が届き、sync と rollup も済んだら、ハブが子の worktree を閉じる (下の
  「子の worktree を閉じる」)。役目を終えた子の worktree を残さない

### 子の worktree を閉じる

閉じる前に、子ごとに次を全部確かめる。1 つでも外れたら閉じず、外れたものと子の worktree をユーザーに見せて聞く。

| 確かめること | 見る手 | 通る形 |
| --- | --- | --- |
| 未 commit・未 push が無い | このマシンの子: `git -C <子の worktree> status --short --branch`。pair したサーバーの子: `hc exec --on <machine> -- git -C <子の worktree> status --short --branch` | 1 行目 (`## …`) だけで、`[ahead N]` が無い。`[gone]` (merge の後に remote の branch が消えた) と、`## HEAD (no branch)` (merge の後の手で `origin/main` に detach した) は通る。upstream の無い branch (`## <branch>` だけ) は外れ |
| 子のチケットが Done (Dev Tracker のあるハブ) | `pjp ticket show TKT-m` | Status が Done |
| 長く動かす子でない | `orca worktree list [--environment <environment>] --json` の、その worktree の `displayName` と、依頼文 | 名前に `常駐` が無く (2.)、依頼文にも動かし続けるとしていない |
| 子の agent が動いていない | `orca worktree ps [--environment <environment>] --json` の、その worktree の `agents[].state` | どれも `working` でない (agent が無い・落ちたのも通る) |

全部通ったら閉じる。pair したサーバーの子は `--environment <environment>` を付ける:

```text
orca worktree list [--environment <environment>] --json
orca worktree rm --worktree id:<repoId>::<path> [--environment <environment>] --delete-branch --json
```

- `--worktree` には `orca worktree list` の `worktrees[].id` (`<repoId>::<path>`) を `id:` を付けて渡す。`active`・`current` は CLI が
  断る (この会話の worktree を指すので、もともと使わない)
- 答えが `result.removed: true` なら閉じた。Orca が子の端末 (agent) を止め、フォルダも消す。`--delete-branch` で branch も消すが、
  GitHub で merge を証明できない branch (レビュー用の branch など) は残り、答えの `preservedBranch` に出る。残った branch は返答に
  書き、力ずくで消さない (`git branch -D` を打たない)。答えに branch の証拠が無くても、消えていることがある
  (`git branch --list <branch>` で見る)
- pair したサーバーが再起動すると、子の agent は落ちて worktree だけが残る。agent の落ちた子も、ほかの確かめが通れば同じ手で閉じる
- 長く動かす子は、ユーザーが止めると言うまで閉じない。止めると言われたら、ほかの確かめを通して閉じる
- ハブ自身の worktree は閉じない (SKILL.md の 5.)

pair したサーバーの形 (1.〜4.) は、2026-12-13 に Windows の Orca (1.4.288) のハブから pair した Linux の Orca (1.4.286) に子を 1 つ立てて
確かめた (`repo add --environment`・`worktree create` の親子とサイドバーの入れ子・dispatch と reply・子からの send が届かないこと・
`--environment` で見る手)。
「子の worktree を閉じる」は、2026-12-15 に Windows の Orca (1.4.288) のハブから確かめた。pair したサーバーの子 2 つ (merge 済み・
チケットが Done・clean) を `orca worktree rm --environment <environment> --worktree id:<repoId>::<path> --delete-branch --json` で閉じ、
答えは `result.removed: true` だけだったが、そのサーバーの `git branch --list` で branch も消え、フォルダも消えた。このマシン (Windows) の
ハブの worktree も同じ手で閉じられ、claude の端末が残っていた worktree も、Orca が端末を止めてフォルダまで消した (動いている process の
cwd を消せない、は Orca 経由の rm では当たらなかった)。このマシンの子を閉じる形は、まだ通して確かめていない。
このマシンの子と SSH 先の子の立て方は、Orca v1.4.304 の CLI のソースから決めたまま。通して確かめたら、ずれをここに書き足す。
