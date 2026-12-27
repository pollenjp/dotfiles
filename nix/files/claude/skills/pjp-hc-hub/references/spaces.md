# pjp-spaces (space の行の 2 行目に会話の端末の address と印、3 行目から解説動画を出す herdr-app の mod)

herdr-app の同梱の spaces mod を写し、会話の端末がいる space の行を 2 行にして、2 行目に会話の端末の hc の address と印
(❓・🌱・🌳[N]・🔄・👀・🗑️・↑ 親の名札)、3 行目から解説動画を 1 本 1 行 (`🎬⏳:<名前>`・`🎬✅:<名前>`) で出す mod。印は label と hc の
親子から、描くたびに作り直す。

## 置き場所と取り付け

| もの | 置き場所 (dotfiles) |
| --- | --- |
| mod (`main.js`・`marks.js`・`mod.json`。herdr-app が読むファイルだけを置く) | `win/herdr-app/mods/pjp-spaces/` |
| 印の計算 (`marks.js`) の写し | `win/herdr-app/mods/pjp-convo-tree/marks.js` (ConvTree のタブの mod。mod のフォルダの外は import できないので同じ中身を置く) |
| 写した元 (同梱の spaces。今は herdr-app 0.1.18 の版。改行は LF) | `win/herdr-app/upstream/spaces/` |
| test | `win/herdr-app/pjp-spaces.test.mjs` (CI の workflow pjp-spaces も流す) |

- 配るのは Windows の runner の手順 `herdr-app-pjp-spaces` (Linux は setup の `bootstrap-herdr-app`)。home の `mods\pjp-spaces\` へ写し、
  layout の sidebar の spaces の block を `"pjp-spaces"` に替える (`win/README.md` の「herdr-app の印 (pjp-spaces)」)。手で写さず、dotfiles の PR を
  merge した後の `dotfiles --self-update apply` で配る
- 印の計算は `marks.js`、描くのは `main.js`。`marks.js` を直したら、ConvTree の mod へ写す
  (`cp win/herdr-app/mods/pjp-spaces/marks.js win/herdr-app/mods/pjp-convo-tree/marks.js`。同じかは試験が見る)
- pjp-spaces の無い herdr-app では、親子・子の数・動いている子を Agents 欄 (hc の親子の木) で見る

## 印

会話ごとに、2 行目の頭に会話の端末の address、その後ろに空白 1 つで印を並べる (子は、`parent` がその端末で `pjp.role` が `child` の生きている
端末)。address を頭に置くので、狭い sidebar で右から切れても、address と `❓` は先に見える。

| 2 行目の頭 | 出すもの |
| --- | --- |
| address | 会話の端末の hc の address。`hc send` が届ける `<hc from="…">` の from と同じ形 (`terminals()` の `address`): このマシンの端末は素の ID (`t53`)、ほかのマシンの端末は `<machine>/<ID>`。印の有無を問わず、会話の端末がいる space の行には必ず出す。印との間は空白 1 つ、字の色は印と同じ |

| 印 | 出すとき |
| --- | --- |
| `❓` | ユーザーの答え・対応を待っている: `status` が blocked (確認の画面) か error か、label `pjp.asking` がある。印の先頭に出し、親の行へは伝えない |
| `🌱` | その端末に親がいる (`parent` が空でない) |
| `🌳[N]` | 生きている子が N 人 |
| `🔄` | 子か孫 (子をたどる) のどれかが working。`🌳[N]` の直後に出す |
| `👀` | 裏の作業が動いている: `records` に working がある (subagent) か、その端末が立てた手伝いの端末 (`pjp.role` の無い生きている端末。`hc run --bg`) が working。会話の状態は問わない。子孫の `👀` も上の親へ伝える |
| `🚦`・`🚀`・`⚠️` | `pjp mq` のキュー状態 (label `pjp.mq` の JSON): `⚠️` (`action`: 要対応) は `❓` の直後、`🚀` (`running`: merge/release 実行中)・`🚦` (`waiting`: キュー待機中) は `👀` の後ろに出す。ホバーに件数と要旨を出す |
| `🗑️` | `pjp.finished` があり、子が 0 人で、working でもなく、`❓` でも `👀` でも `pjp.mq` でもなく、作っている解説動画 (3 行目の `🎬⏳`) も無い |
| `↑ TKT-n` (親の名札) | 親の端末の `pjp.ticket`。無ければ (チケットの無い会話) 親の space の名前 (チケットの ID で始まる名前なら ID だけ)。親が `terminals()` にいなければ出さない |

解説動画は 3 行目から 1 本 1 行で出す (名前は `pjp mark video start` に渡した字)。

| 行 | 出すとき |
| --- | --- |
| `🎬⏳:<名前>` | 解説動画を 1 本作っている (作り始めから載せ終えるまで。`pjp mark video start` から `done` まで) |
| `🎬✅:<名前>` | 解説動画を 1 本作り終えて載せたが、ユーザーがまだ見ていない。見たと言われて `pjp mark video watched` が外すまで出る |

- 例: ハブの space に `t53 🌳[2]🔄`、子の space に `<machine>/t10d 🌱 ↑ panel を直す` (チケットのあるハブなら `↑ TKT-n`)、子を片付けて
  閉じた会話に `t53 🗑️`、問いを出したハブに `t53 ❓🌳[2]`、印の無い会話に `t53`
- 会話: 生きている端末のうち、label `pjp.role` が `hub` か `child` のもの・生きている子 (`pjp.role=child`) のいるもの・解説動画の印のあるもの
  (手伝いの端末を除く)
- `❓` は `status` の done だけでは出さない (子の報告や merge を待つ会話も done になる)。文の問いは `pjp mark asking` で知らせる。親の行へは
  伝えない (子の blocked・error は hc が親に知らせる)
- `👀` は、`records` に載る動いている subagent と、手伝いの端末 (`pjp.role` の無い、`hc run --bg` の端末) が working のとき。裏の Bash
  (`run_in_background`) と Monitor は `records` に載らないので出ない。手伝いの端末は子ではないので、`🌳[N]` と `🔄` には数えない
- 解説動画の行のもとは label `pjp.video.<作り始めた日時>` (1 行の JSON: `name`・`state`・`started`・`ended`・`from`)。会話・手伝い・子孫の
  端末の動画を集め、作っているものを先に、作り始めた順に並べる。同じ動画の写しは 1 本に数える。`pjp mark video stop` が
  やめた動画の、`watched` が見た動画の印を外す (作りかけの印が残ると 🗑️ が出ない)。`pjp child cleanup` は見ていない動画の印を
  親の端末へ移し、`restart` は新しい端末へ引き継ぐ
- 1 つの space に会話が 2 つ以上あると、会話ごとに address と名札 (`pjp.ticket`・英字・名前) を付けて「 │ 」で区切る (tab の順、同じ tab なら
  作った順)。動画の行はその space の分をまとめて出す
- 2 行目と動画の行のホバーに、会話ごとの説明 (チケット・端末・待っているもの・親・子・動いている裏の作業・動画ごとの状態・時刻) が出る。
  `pjp mark show` の動画の行も同じ形
- 端末の space は label `herdr.space` で引く (ほかのマシンの端末の id には頭に `<machine>/` を足す)。label が無ければ、映っているペインから引く

## 行の形

- 会話の端末がいる space の行は 2 行 (高さ 44。本体の下に字下げした worktree の行は 42): 1 行目に avatar と名前、2 行目に address・印と、右に
  git (repo・branch・ahead/behind)。会話の端末がいない space は同梱と同じ 1 行
- 解説動画は 3 行目から 1 本 1 行 (行ごとに 17)。作っている間は黄、見ていない間は緑。長い名前は行の幅で `…` になる。動画の行が増減すると、
  下の行がずれる
- 2 行目の git は、address と印が取った残りに出す (溢れたら git の側が `…`。印だけでも溢れたら右の端から `…`)
- 印の無い会話でも 2 行のまま (印の付け外しで行の高さが変わらないように)
- 細い表示 (sidebar が 160px 未満) では、space のセルのホバーに名前・2 行目・動画の行が出る
- 一覧を表示中の space の行へスクロールするのは、表示中の space か位置が替わった・mod の大きさが替わったときだけ (動画の行の増減で、
  ユーザーのスクロールを戻さない)

## 名前の置き場所

- space (名前・folder・tab・ペイン) は、マシンごとに、そのマシンの hc の core の doc `herdr-app` にある (`hc connect` の `doc.get`・`doc.set`。
  値は `{"spaces": [{"id", "name", "folder", "tabs": […]}]}`)。端末の label `herdr.space` は、その中の `spaces[].id`
- herdr-app は doc の変わりを読んで描き直すので、herdr-app の無いマシンで doc を書き替えても付いてくる。`pjp mark name` は、herdr-app の
  あるマシンでは `herdr-app do space.rename`、無いマシンではその端末の space の `name` だけを doc で書き替える
- herdr-app は、知らない id の label を付けた端末を見ると、その id の space を作る (name は空)。既に space にいる端末の label を付け替えても
  動かない。space の最後の端末を消すと space を消す。doc から space を消しても、中の端末は終わらない (`pjp child new`・`restart`・`cleanup` は、
  これに沿って space の名前を保つ・片付ける)

## 名前の幅

**決まり: space の名前は 42 桁に収める** (半角 1 桁、全角 (漢字・かな・全角の記号) と絵文字 2 桁)。2 行の行の名前は 1 行目の幅いっぱいまで
出て、溢れた分は `…` になる。

| 名前 | 使える桁 |
| --- | --- |
| ハブの会話 `<short-desc>` (`pjp mark name`。チケットがあれば `TKT-n <short-desc>`) | short-desc は 42 桁 (全角だけなら 21 字)。チケットの ID を頭に付けるなら、その分を引く (`TKT-` と 3 桁の数と空白の 8 桁なら、残り 34 桁・全角 17 字) |
| 子 `<英字> <repo>: <一言>` (`pjp child new --label '<repo>: <一言>'`) | `--label` は 42 桁から `A ` (2 桁。AA 以降は 3 桁) を引いた 40 桁。一言はさらに `<repo>: ` を引いた残り (`claude-skills: ` なら 25 桁・全角 12 字、`dotfiles: ` なら 30 桁・全角 15 字) |

- sidebar の幅 406px (ユーザーの今の幅) の、worktree の行の半角で決めた (全角を 2 桁と数えると、全角まじりでも収まる)。前に測った worktree の
  行の半角・全角の字数は、268px で 24・14、406px で 42・24、480px で 52・30 (字下げの無い行はどれも 2 字ほど多い)。幅を大きく替えたら、
  下の「確かめ用の props」の物差しで測り直して、この決まりを直す
- 解説動画の印の名前も 42 桁に収める (3 行目の動画の行に出しきれる)

## 確かめ用の props

layout の sidebar では付けない。ペインに開いて確かめるときに渡す。

| props | すること |
| --- | --- |
| `"debug": true` | 一覧の上に物差しの行を 4 本 (字下げの無い行と worktree の行に、半角 70 字・全角 40 字を 1 本ずつ。10 字ごとに `A`・`B`… と `十`・`廿`・`卅`・`卌` の目盛り。動画が 1 本ある行の形で、1 行目が名前、3 行目が `🎬⏳:` の後ろに同じ物差しを置いた動画の行)、一覧の下に印に使う生の値 (`terminals()` の件数とキー、space の id、会話の端末と解説動画の label のある端末ごとの address・parent・status・report・records・labels と、読んだ動画ごとの `video <address> <キー>: <state> <started>〜<ended> <name>` の行) を出す |
| `"width": <px>` | その幅で並べる (ペインで sidebar の幅を写す。今の sidebar は 406 (layout の `.state` の sidebar の size)、layout main の既定は 268) |

## 確かめ方 (Windows。herdr-app の窓が要る)

Linux (SSH 先・WSL) には herdr-app が無いので、窓で見る確かめは Windows のハブの会話がする。mod を一時の名前 `pjp-spaces-try` で置いて
ペインに開き、shot で見て、片付ける。ユーザーの layout は替えない (差し替えは dotfiles)。

PowerShell から herdr-app を打つときは、いつも出力を pipeline に流す (`| Out-String`・`| Out-Null`)。GUI の exe なので、流さないと終わりを
待たず、出力は空・`$LASTEXITCODE` は前の値のままになる。

1. 置いて check する (PowerShell。clone の作業ツリーと index には触らない)

   ```powershell
   $hh = if ($env:HERDR_APP_HOME) { $env:HERDR_APP_HOME } elseif ($env:XDG_CONFIG_HOME) { Join-Path $env:XDG_CONFIG_HOME 'herdr-app' } else { Join-Path $HOME '.config\herdr-app' }
   $clone = Join-Path $HOME 'ghq\github.com\pollenjp\dotfiles'
   git -C $clone fetch origin <確かめる branch か main>
   $zip = Join-Path $env:TEMP 'pjp-spaces-try.zip'; $tmp = Join-Path $env:TEMP 'pjp-spaces-try'
   git -C $clone archive --format=zip -o $zip FETCH_HEAD win/herdr-app/mods/pjp-spaces
   Expand-Archive -Path $zip -DestinationPath $tmp -Force
   Copy-Item -Recurse (Join-Path $tmp 'win\herdr-app\mods\pjp-spaces') (Join-Path $hh 'mods\pjp-spaces-try')
   herdr-app check (Join-Path $hh 'mods\pjp-spaces-try') | Out-String
   "check: $LASTEXITCODE"
   ```

2. ペインに開く: panel のまとめのペイン (控え `<scratchpad>\hub-panel-panes.json` の `summary`) の下に `pane.split` で開く。props は
   `{"debug": true, "width": <px>}` (px は今の sidebar の幅と layout の既定の 268。一覧の下の生の値まで見るなら、背の高いペインに
   開く)。ID はペインの控えに書き足す (閉じるときに使う。panel を開き直す前に閉じる。開き直すと控えを書き直し、ID が消える)

   ```powershell
   $arg = @{ direction = 'down'; pane = '<まとめのペイン>'; mod = 'pjp-spaces-try'; props = @{ debug = $true; width = 406 } } | ConvertTo-Json -Compress
   $r = (herdr-app do pane.split $arg | Out-String).Trim()
   "split: $LASTEXITCODE $r"
   ```

3. `herdr-app shot <scratchpad の png> | Out-Null` で撮り、Read で見る (ハブの tab に替えた直後は、前の tab の絵が撮れることが
   ある。描き直してから撮る)。開いてから 6 秒ほど待って撮る (直後は git の確かめが済む前の絵になる)
   - 2 行目の頭の address が、その space の会話の端末の address (`hc ls --json`・`pjp child ls`。子からの `<hc from="…">` と同じ字) か。
     ハブの space は素の ID (`t53`)、ほかのマシンの子の space は `<machine>/<ID>`。avatar の右下 (1 行目の名前の頭と同じ字下げ) に出て、印は
     その後ろに空白 1 つで並ぶか。印の無い会話の space にも address だけが出るか
   - 印が `hc ls --json`・`pjp child ls` の親子と label に合うか (ハブの space に `🌳[子の数]`、子の space に `🌱 ↑ <親の名札>` (親のチケットか、無ければ親の space の名前)、
     動いている子があれば `🔄`)。絵文字が欠けずに出るか、2 行の行の字と字下げが詰まりすぎていないか
   - 一覧の下の生の値: `keys:` に `labels`・`parent`・`status` があるか、ほかのマシンの子の `parent` が素の端末の ID
     (`t1m` の形) か、space の id の頭に `<machine>/` が付くか
   - `👀`: 会話で subagent を走らせている間 (`hc get <会話の端末> --json` に `records` が載っている間) に shot を撮り、その会話の
     space に `👀` が出るか (herdr-app を上げたら見直す)。subagent に前景で
     `Start-Sleep -Seconds 120` だけを打たせると、harness が止める (subagent は背景に回してすぐターンを終え、`records` から消える)。
     合図のファイルができるまで 2 秒ごとに見る loop を前景で打たせ、撮ってからファイルを作ると撮れる
   - `❓`: 会話で `pjp mark asking '<要旨>'` を打って shot を撮り、その会話の行の印の先頭に `❓` が出るか、印のホバーの先頭に
     `待っている (問い: <要旨>)` が出るか、`pjp mark answered` で消えるか。確認の画面 (AskUserQuestion など) で止まっている会話
     (`hc get <会話の端末> --json` の `status` が blocked) の行にも出るか (herdr-app か Claude Code を上げたら見直す)。子の `❓` が親の行に伝わらないか、`pjp.finished` のある会話で `🗑️` と並ばないか。sidebar を
     狭くし (width 268)、branch が長い worktree の行でも、2 行目の印 (`❓` を含む) が残って git の側が `…` で切れるか
   - 解説動画の行: ハブの端末と子の端末に `pjp.video.<id>` の label を付けて (`hc label <端末> 'pjp.video.<id>={"name":"…","state":"making","started":"…"}'`。
     本物の会話で付けるなら `pjp mark video start`) shot を撮り、子の行の 3 行目から `🎬⏳:<名前>` が 1 本 1 行で出るか、2 行目に
     動画の印が無いか、ハブの行に子の分も並ぶか、⏳ が ✅ より先か、動画の行と 2 行目の印のホバー、`pjp.finished` を付けた会話で
     ✅ だけなら 2 行目に `🗑️` が出て、⏳ があれば消えるか、width 268 で長い名前が行の幅で `…` になるかを見る。終わったら付けた
     label を `key=` で外す
   - スクロール: ユーザーに、表示中の space の行が見えなくなるまでペインの一覧をスクロールしてもらい (1 回で済むよう、動画の行の
     ある子の行が見える所まで)、その間に子の端末の ⏳ を付け外しして、一覧が表示中の space の行へ戻らないかを見る。続けて
     確かめのペインの高さを替え (ペインを `pane.split` で割ってから閉じるなど)、一覧が表示中の space の行まで戻るかを見る (元の、
     mod の大きさが替わったときに表示中の space を見せる働き)
   - 名前の幅: 物差しの行で、字下げの無い行と worktree の行の、半角と全角それぞれの最後に見えた目盛りを読む (1 行目が名前、3 行目が
     動画の行)。props の width を替えて開き直し (今の sidebar の幅・268・480)、同じく読む
4. 片付ける: 開いたペインを ID を指して閉じ (`pane.close` を ID なしで打たない)、`<home>\mods\pjp-spaces-try` と
   `$zip`・`$tmp` を消す

## herdr-app を上げたら (元との差を取り込む)

herdr-app は起動のたびに同梱の mod を書き戻すので、上げた後の Windows には新しい元しか残らない。3-way で取り込む基に、
`upstream/spaces/` に写した元を残してある。足した・替えた所には `pjp-spaces:` の注がある。

```sh
# dotfiles の worktree の root で。新しい元は Windows の herdr-app の home から (WSL なら /mnt/c/Users/<Windows のユーザー名>/.config/herdr-app)
new=/mnt/c/Users/<Windows のユーザー名>/.config/herdr-app/mods/spaces
tr -d '\r' <"$new/main.js" >"<scratchpad>/spaces-new.js"
git merge-file win/herdr-app/mods/pjp-spaces/main.js win/herdr-app/upstream/spaces/main.js "<scratchpad>/spaces-new.js"
# 衝突 (<<<<<<<) があれば直す。済んだら元の写しを新しい版にする
tr -d '\r' <"$new/main.js" >win/herdr-app/upstream/spaces/main.js
tr -d '\r' <"$new/mod.json" >win/herdr-app/upstream/spaces/mod.json
```

- `main.js` の頭の注とこのファイルの「写した元の版」(今は herdr-app 0.1.18) を新しい版に替える。元の `mod.json` が変わっていたら、
  pjp-spaces の `mod.json` (title だけ違う) にも写す
- 元は同梱の `mods/spaces` (0.1.19 からの main が Spaces を描く `sheet-side` の `spaces.js` ではない)。0.1.19 からの main はこの元を使わないが、
  元は自分の layout から使える mod として同梱に残る (0.1.20 の同梱の `AGENTS.md`)。同梱から元が外れたら、元と差し替え方を決め直す。同梱の main の
  spaces を指す block の形が変わると、runner の手順 `herdr-app-pjp-spaces` は pjp-main を前のままにして ⚠ で知らせる (dotfiles の `win/README.md`
  の「herdr-app の印 (pjp-spaces)」)。そのときも差し替え方を決め直す
- 元のソースは公開の `herdrdev/herdr-app` の tag `v<版>` の `defaults/mods/spaces/` にもある (LF。Windows の home の写しは CRLF)。上の手順の
  Windows の写しの代わりに、tag の中身を元にしてよい
- 元の一覧の `on_size_change` (表示中の space を見せ直す) は、pjp-spaces では mod の root に移してある (「行の形」)。元のその辺りが
  変わったら、root に付けたままになるように取り込む (一覧の要素に戻すと、行の高さが替わるたびにスクロールが戻る)
- dotfiles の root で `node --test win/herdr-app/pjp-spaces.test.mjs` と下の型の確かめを流し、Windows で「確かめ方」を流してから PR にする

## 直したら

- `node --test win/herdr-app/pjp-spaces.test.mjs win/herdr-app/pjp-convo-tree.test.mjs` (dotfiles の root で。CI の workflow pjp-spaces も
  流す): 印の計算 (`spaceMarks`) と、偽の要素で `render` を通した行の形 (高さ・2 行目と動画の行の文字・ホバー・rail・props) と、ConvTree の
  `marks.js` が写しと同じかを見る
- 型 (herdr-app の型が手元にあるとき): herdr-app が mod のフォルダに書く `gpui-kit.d.ts` (herdr の型も入る) を `main.js` と同じ
  一時ディレクトリに写し、次の tsconfig で `tsc -p <dir>/tsconfig.json` (tsc は dotfiles の devShell に無い。手元に無ければこの確かめを
  飛ばし、PR の本文にそう書く)。同梱の spaces でも出る色の型の
  `TS2345` (`` `#${string}` `` に string を渡す) 4 件と、同梱 (0.1.16) の `both()` の `TS2339` (`PromiseSettledResult` の
  `value`) 1 件だけなら通り (2026-11-19 に 0.1.16 の `gpui-kit.d.ts` で、同梱の spaces にも同じ 5 件が出ると確かめた)

  ```json
  { "compilerOptions": { "target": "ES2022", "module": "ES2022", "moduleResolution": "bundler", "lib": ["ES2022"],
      "allowJs": true, "checkJs": true, "strict": false, "skipLibCheck": true, "noEmit": true },
    "files": ["main.js", "gpui-kit.d.ts"] }
  ```

- 窓での確かめ (`herdr-app check`・shot) は Windows で上の「確かめ方」
