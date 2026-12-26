# 子を立てて、報告を受け、片付けるまで (ふだんの手)

次を頼む・effort を上げる・道具が止まった・`!!` が出たときの手は `references/delegate.md`。引数と出力の正は `pjp child --help`・
`hc <command> --help`・`hc --skill`。

## 起動する

1. 立てる前 (方針の承認を取る案を出す前も) に `pjp child rules` を読み、それに従って CLI (既定は親と同じ CLI)・性能レベル (`L1`〜`L4`) に
   対応する model と effort・account を選ぶ。手元と既定の
   両方が変わったと出たら、差分を見せてどちらを取り込むかをユーザーに聞く (`--force`・`--accept-local` を自分で選ばない)。案と承認を取る
   文では、子を repo の名前で呼ぶ (英字はまだ無い)
2. 依頼を Write で scratchpad のファイルに書く (下の「依頼の雛形」)。合計 30,000 字 (UTF-16) を超えると断られるので、長い資料は、子の
   worktree から読める所を指す
3. 立てる。`--dry-run` は何も作らず、選んだマシンとアカウント、worktree のパスと英字を出す:

   ```text
   pjp child new --repo <owner/repo> --label '<repo>: <一言>' --agent <名前> --brief <依頼のファイル> [--on <machine>]
                 [--cli claude|agy|codex] [--model <id>] [--effort <値>] [--no-effort-cap] [--pack <pack>]… [--synced <名前>]…
                 [--chrome] [--account <名前>|default]
   ```

- **子のマシン (`--on`):** 省くと (`hub.toml` の `default_machine` が無ければ) SSH 先の Linux を空きの多い順に自動で選び、無ければ手元の
  WSL (重い作業・nix や bash の試験の要る作業・どのマシンでもできる作業は省く。重い作業は、手元や親の subagent より SSH 先がよい)。
  WSL でしか動かない作業 (Claude in Chrome・WSL の中を直す・`/mnt/c` や Windows の道具を使う) は `--on wsl`、Windows にある中身・Windows 向けの
  ファイル (`win/`・PowerShell) は Windows のハブから `--on local` (nix や bash の試験も要るなら `--on` を省く。Windows で流せない確かめは
  CI に任せて PR の本文に書かせる)
- **CLI (`--cli`)・model:** 省くと `hub.toml` の `[child]`、無ければ親と同じ CLI。**effort の名前や上限の違いを理由に、ハブが勝手に別の CLI へ
  切り替えない** (性能の強さは `child-rules.md` の 4 段階性能レベル × CLI 別 `(model, effort)` 対応表で、親と同じ CLI のまま選ぶ)。`--pack` は
  `claude` と `agy`、`--synced`・`--account`・`--chrome` は `claude` の子だけ
- **`--chrome`:** Claude in Chrome を使わせる子だけ (`references/chrome.md`)
- **アカウント:** 子はハブと同じ Claude のアカウントで立つ (`--account` で替える)。子のマシンに用意が無ければ何も作らずに止まる
- **名前:** `--agent` は 1〜32 字の a-z・0-9・`-`・`_`。何の子か分かる名前にする (`dotfiles-ssh` など。worktree と branch の名前にもなる)。space の
  名前は 42 桁 (半角 1・全角と絵文字 2) で、`--label` に使えるのは頭の `A ` を引いた 40 桁
- **作業場所:** 既定の branch から `worktree/<名前>` を切り、`~/.herdr/worktrees/<repo>/<名前>` に置く (名前が重なると `-2` が付く。切る元を
  替えるなら `--base <branch>`)。repo の worktree でない子は、`--checkout '<子のマシンの repo>'` (origin の無い `~/h` などから worktree を切る) か
  `--dir '<子のマシンのディレクトリ>'` (worktree を作らない)。既にあるパスは `--on <machine>` で名指しする (自動は、同じパスのほかの
  マシンを選びうる。`--checkout` は省くと止まる)。`~` を含むパスは `'~/x'` と囲む (PowerShell では、囲まないと Windows のホームになる)
- 出力の `note 用:` の行は、子を記録するときにそのまま貼れる

### 子を英字で呼ぶ

- 英字は `pjp child new` の出力 (`子 A を立てた: …`) から取り、「子 A」と呼ぶ。自分で振らない
- 英字は親のチケット (この端末の label `pjp.ticket`。無ければこの端末の住所 `t-t8`) ごとに A・B・… と振られ、片付けた子・立てられなかった
  子の英字は使い回さない

### 起動直後の画面

`pjp child new`・`restart` は、子が状態を報告するまで最長 30 秒待つ。`状態: working` と出れば済み。確認の画面 (`mise` の trust 確認も) で止まった・報告が無い・
claude が終わったときは、画面と `!!` の行が出る。

1. 画面を読む (足りなければ `pjp child read <英字> --lines 0`)
2. 下の「答えてよい範囲」なら、その手順どおりに `hc keys <子の端末> <キー>…` で答え (並びと初期選択は画面で確かめる。承認が 2 番目なら `down enter`、
   `mise` の trust 確認は初期選択が `No` なので下の「mise の trust 確認画面」の事前審査をしてから `All` を選ぶ)、ほかの画面はユーザーに聞く
3. 答えたら `pjp child ls`・`pjp child read <英字> --lines 0` で working になったか (続いて worktree の信頼確認など次の画面が出ていないかも) を見る
   (`hc wait <子の端末>` は働き終わるまで待つので使わない)

## effort を選ぶ

親 (ハブ) と同じ CLI を既定とし (`--cli` を省く。effort の名前や上限の違いを理由に別 CLI へ勝手に切り替えない)、`pjp child rules` が出す
`~/.config/pjp/child-rules.md` の 4 段階性能レベル (`L1 (light)`・`L2 (standard・既定)`・`L3 (deep)`・`L4 (top)`) × CLI 別 `(model, effort)`
対応表で `--model` と `--effort` を選ぶ (PC ごとに書き換えられる)。

- 手順: まず子に任せる作業から性能レベル (`L1`〜`L4`) を決め、次に使う CLI (既定は親と同じ CLI) × レベルで対応表を引いて `--model` と
  `--effort` の両方を渡す
- `~/.config/pjp/hub.toml` の `[child]` / `[child.<cli>]` は表より先に効く: `default_cli`・`default_effort`・`model` があればそちらを
  優先し、`max_effort` は明示の `--effort` にも効く上限 (例外的に外すときだけ `--no-effort-cap`)
- `child-rules.md` が無いときの既定は `L2 (standard)` 相当 (`claude`・`agy` は `high`、`codex` は `medium`)。ミスが致命的な作業
  (セキュリティ・認証・secret・権限、戻しにくい操作、public な repo、全部の会話・マシンに効く土台) は `L3 (deep)` 以上、ゼロからの設計や
  原因の分からない不具合など深い思考が要る作業は `L4 (top)`
- ユーザーが CLI や生の `--model`・`--effort` (`low`・`medium`・`high`・`xhigh`・`max`) を名指ししたときは、表よりそちらを優先し丸めずに渡す
- 起動の `--model`・`--effort` は抜かない (抜けると settings や CLI の既定で立つ)。その起動だけに効き、`--continue` で続けても
  引き継がない。`claude` の子では env の `CLAUDE_CODE_EFFORT_LEVEL` は使わない (`--effort` や skill の上書きより強い)
- 子の「effort の手応え」で足りなかったわけが依頼文の言い落としなら、下の雛形の注意書きを直す案をユーザーに出し、承認を得てから PR にする
  (この skill は dotfiles の `nix/files/claude/skills/pjp-hc-child/`)

### 告げる・残す

- 方針の承認を取る文に、既定 (`L2 (standard)`) でない子ごとに 1 行「<子の repo・一言>: <レベル> (<CLI>・<model>・effort <値>・<理由>)」を
  並べ、ほかに子がいれば「ほかの子は既定の L2 (standard)」と添える。どの子も既定なら触れない
- 承認の往復をしない依頼と、承認の後で足す子では聞かず、子を立てたと伝えるときに同じ形で添える
- 依頼文の「この子は <レベル> (model <model>・effort <effort>) で立てた (<理由>)」を、渡した値で埋める。子は「effort の手応え」に、
  足りたかと使用 model・effort (`claude` の子は `$CLAUDE_EFFORT` も) を書いて返す。渡した値と違えば、わけを見る
  (`--model`・`--effort` の抜けや写し違え、env の `CLAUDE_CODE_EFFORT_LEVEL`、組織の上限)

## pack を渡す

話題ごとの pack の skill は、一覧で名前だけになっている (agy では出ない。常駐の skill と入口 `pjp-pack-<pack>` は説明つき)。子が使いそうな
pack は、`pjp child new --pack <pack>` で説明つきに戻す (起動のときだけ効く)。skill 名を手で並べない。入口の無い pack では、何も立てずに
止まる (入口はほとんどが private な claude-skills にある。`pjp pack list` で確かめる)。同期された skill (pdf・docx・xlsx・pptx など) が
要る子には `--synced <名前>` を足す (名前は `pjp pack list` の最後の行)。

渡しすぎない (説明つきの一覧の枠を使う)。1〜2 個に絞り、迷ったら渡さない (子は入口を読んで名前で呼べる)。

| 子の repo・依頼の話題 | 渡す pack |
| --- | --- |
| dotfiles (Nix・home-manager・setup)・この PC の手入れ | `machine` |
| docs・ADR・textbook・README を書く・OSS の repo を出す | `docs` (図を描くなら `diagram` も) |
| 図を描く・直す | `diagram` |
| 依存の更新・脆弱性の点検 | `repo` |
| ブラウザの自動化・e2e のスクリーンショットの仕組みを入れる | `browser` |
| コードを書く repo (Rust・Go・Node.js・Python・Terraform・Ansible) | 渡さない (rule が言語の skill を名前で呼ばせる) |
| claude-skills の skill を直す | 直す skill の主の pack (`pjp pack list`。常駐の skill と lang の skill なら渡さない) |
| PDF・Word・Excel・PowerPoint を読む・作る | `--synced pdf` など |
| どれにも当たらない | 渡さない |

- Notion・解説動画・記事の題材の作業に渡す pack は、足し分の skill `pjp-hc-child-private` (skill の一覧にあれば) の手
- pack と skill の今の組は `pjp pack list`、割り当てと目録の食い違いは `pjp pack check`

## 待つ・読む

- 子の報告は、この会話の入力に `<hc from="<machine>/t13">子 A: …</hc>` の形で届き、次のターンになる。子が止まった・終わったときも hc が
  知らせるので、待たなくても取りこぼさない。ほかにすることが無ければ、`hc wait --children any --timeout 3600` を裏で流してよい
  (`reason: message` は次の入力に文が届いた、`timeout` は失敗でなく待ち直す)
- 届いたら `pjp child read <英字> --lines 120` で画面を読む (子が working・blocked の間は、画面だけが返る)。終わったかは最後の見出し
  「## 報告 …」で見分ける (PR の URL では見分けない。最後の発言の最初の行が「作業中」なら終わっていない。見出しが範囲の外なら `--lines` を
  増やす)
- 立てた子と状態は `pjp child ls` (`working`・`idle`・`blocked`・`報告なし`・`Claude が動いていない`)

## 子の質問と確認の画面

- 書いて止まった質問: ユーザーに聞き、答えを Write でファイルに書いて `pjp child send <英字> --file <答え>` で送る。同じ作業の続き (レビューの
  直し・rebase・merge の後にすること) の依頼も同じ手で送ってよい (画面の「NN% left」が 30% 未満なら、先に compact。別の作業か次の作業なら
  送る前に `references/delegate.md` の「前の作業の子に次を頼むか」)
- `send` が止まった・`started: 不明` と出たら、送り直す前に `references/delegate.md` の「依頼を送る (起動の後)」を見る。子の画面が
  「Compacted while idle」の間は、要約が終わってから送る
- 送った文は `<hc from="<この端末>">…</hc>` の文として届くので、`/effort`・`/exit`・`/compact` のような command は効かない (effort を上げる・
  compact する手は `references/delegate.md`)
- 確認の画面 (blocked): `pjp child read <英字> --lines 0` で画面を読み、下の「答えてよい範囲」なら `hc keys <子の端末> <キー>…` で答え、外なら
  ユーザーに聞く。`--force` で確認を飛ばさない

## 答えてよい範囲

子が確認の画面 (blocked や、起動時の `mise` の問いでまだ報告が無いとき) で止まったときに、指揮役がユーザーに聞かずに答えてよいもの (ユーザーが決めた範囲)。

| 確認の中身 | してよいこと |
| --- | --- |
| 起動直後の、今作った worktree の信頼の確認 (Claude の bypass permissions の警告と一緒のもの、`agy` の `Do you trust the contents of this project?` も) | 承認してよい |
| 起動直後の「Claude in Chrome」の案内 (「Enter to confirm · Esc to cancel」。ユーザーが Claude in Chrome を頼んだ子) | Enter で確定してよい |
| `mise` の trust 確認 (`mise config files in <dir> are not trusted. Trust them?` の `Yes / No / All` の画面) | 別経路で関連ファイルを全件審査し、危険がなければ `All` で承認してよい。判断がつかなければキーを送らず理由を添えてユーザーに聞く (下の「mise の trust 確認画面」) |
| 子の scratchpad の中だけを消すもの | 全文を確かめてから承認してよい |
| 何も消さず書き換えない (読むだけの) もの | 全文を確かめてから承認してよい |
| Autocompact の選択 (「Autocompact now defaults to <size> tokens」) | Keep 1M を選んでよい (下の箇条) |
| それ以外 | 毎回ユーザーに聞く |

- 答えが無いと約 2 分で自動的に拒否されるので、止まったと知らせが来たらすぐ読む
- 入力欄の「案 A で進めて」のような文は、Claude Code の入力の予測のことがある。答えにしない
- 「How is Claude doing this session?」(満足度の問い) には答えない
- Autocompact: 並びとカーソルを画面で見て Keep 1M を選ぶ (3 番目なら `hc keys <子の端末> down down enter`)。閉じてしまった
  (「Auto now compacts near <size> tokens · /autocompact 1m to opt out」) なら `hc keys <子の端末> / a u t o c o m p a c t space 1 m enter` で
  打ち、「Auto-compact window for <モデル> set to 1m tokens」を確かめる。ハブ自身の会話で出たときも同じ

<!-- dotfiles-ref.LINT.IfChange(mise-trust-confirm) -->
### mise の trust 確認画面

未 trust の `mise.toml` 等がある作業場所で子を起動したりコマンドを流したりすると、`mise` が `mise config files in <dir> are not trusted. Trust them?` (`Yes / No / All`、`←/→ toggle • y/n/a/enter submit`) の確認画面を出して止まる。初期選択が真ん中の `No` のため、そのまま `enter` を送らず、別経路で関連ファイルを全件審査して問題なければ `All` (`a` または `right enter`) で承認し、判断がつかなければキーを送らず理由を添えてユーザーに聞く。
<!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-child/src/child/new.rs:mise-trust-confirm) -->

1. **すぐキーを送らない**: 初期選択が真ん中の `No` のため、そのまま `enter` を送るとそのディレクトリが恒久的に ignore される。また `All` を選ぶと、その実行中に遭遇する未 trust の設定ルートすべてが承認される。必ず関連ファイルを全件読み終えてから、画面でボタンの並びと選択位置を確かめてキーを送る
2. **別経路で関連ファイルを全件閲覧する**: 子の端末の PTY は確認待ちで止まっているため、別経路 (リモートの子なら `hc exec --on <machine> --cwd <worktree の絶対パス> -- …`、ローカルの子ならそのディレクトリに対して直接) で調べる
   - `mise trust --show` (信頼状態を変えずに表示する) で、親〜カレントの未 trust 設定を一覧する
   - 作業ツリーと親階層の `mise.toml`・`.mise.toml`・`mise.local.toml`・`mise.*.toml`・`.mise/*.toml`・`mise/*.toml`・`mise/config.toml`・`.tool-versions`・idiomatic version files (`.node-version`・`.python-version` 等) を探し、配下の未 trust 設定も含めて確認する
   - 見つかった設定から参照されるファイル (`[env]` の `_.file` / `_.source`、`[settings]` の `env_file`、`[tasks]` の `file` / `dir` / `includes`、タスクディレクトリ (`.mise/tasks/`・`mise/tasks/` 等) のスクリプト、symlink 先など) もすべて読む
3. **安全性チェック (確認する危険要素)**:
   - `[hooks]` (`enter` / `leave` / `cd` / `preinstall` / `postinstall` / `watch` 等) に意図しないコマンド・外部通信・破壊的操作がないか
   - `[env]` の `_.source` (シェル実行)、`_.file` / `env_file`、Tera テンプレート構文 (`{{ exec(...) }}` 等) によるコマンド実行・不審な環境改変がないか
   - `[tools]` のインラインオプション (`postinstall`、`url`、`api_url`、`git` ソース、tarball 等) やカスタム `[plugins]` / backend、`path:` 指定 (既存コマンド乗っ取りの恐れ) による危険なツール install や自動実行がないか
   - `[settings]` にセキュリティを下げる設定 (`minimum_release_age` の無効化、`paranoid` / `yes` / `trusted_config_paths` の書き換え等) がないか
   - symlink がプロジェクト外 (グローバル設定や別ディレクトリ) を指していないか
   - 難読化・エンコードされた文字列、未確認 URL からのダウンロード・パイプ実行 (`curl … | sh` 等)、読めない・大きすぎて全件確認できないファイルがないか
4. **承認してよい場合**: 関連するすべてを読み終え、危険な自動スクリプト実行や意図しないツール install が走らないと明確に判断できたときだけ、画面 (`pjp child read <英字> --lines 0`) でボタンの並びと選択位置を確かめたうえで、`hc keys <子の端末> …` で `All` (`←/→ toggle • y/n/a/enter submit` の画面なら `hc keys <子の端末> a`、または初期選択 `No` から `hc keys <子の端末> right enter`) を選んで承認する。承認後、`pjp child ls`・`pjp child read <英字> --lines 0` で起動が進んだか (続いて worktree の信頼確認などが出ていないかも) を確かめる
5. **ユーザーに判断を仰ぐ場合**: 1 つでも危険・不審な要素がある、参照先まで見切れない、または安全と言い切れないときは、キーを送らず (`No` を押して ignore にしない)、確認したファイル一覧と判断できなかった理由 (該当箇所・懸念点) を添えてユーザーに聞く

## 片付け

worktree の子は、PR が merge され、commit していない変更が無くなってから。PR の無い子は、作業が済んでから (チケットのある子は Done に
なってから)。

1. merge の直前に、同じファイル (README の表・Cargo.lock など) を触る並行の PR があれば、fetch して `git merge-tree --write-tree --name-only
   <A> <B>` で衝突を確かめ直す
2. merge されたら、子の報告の「merge の後にすること」を済ませる:
   - 子がするもの: merge したことを伝えて頼む (`pjp child send`)。流した結果を commit する PR が要れば出してよいことと、済んだら最初の依頼と
     同じ形の「## 報告 子 <英字>」で止まることを添え、その報告を待つ。済まなかったと返ったら、片付けずにユーザーに聞く
   - ユーザーがするもの (pull・setup など): 指揮役は打たず、報告で伝える。終わるのは待たない
   - 流した結果の PR が出たら、その PR が merge されるまで片付けない。ユーザーの CLAUDE.md などが、出したらすぐ merge すると決めた PR は子が
     merge するので、報告に merge したとあればそのまま進む (ユーザーに merge してよいかを聞かない)
3. `pjp child cleanup <英字>` (PR の無い子は `--no-pr`。先に見るなら `--dry-run`)。道具が PR の merge・変更の有る無し・孫・働いていないかを
   確かめ、端末・space・worktree・branch を片付ける。止まったら `references/delegate.md` の「片付けが止まったとき」。打ち直してよい。
   子の端末を手で消して (`hc kill`・`hc rm`) 立て直さない (herdr-app の無いマシンでは space ごと消える)

## 依頼の雛形

`<…>` を埋める。子は依頼文と、その repo の CLAUDE.md・skill だけを頼りに動くので、今の会話で決まったことは書き写す。

- `<worktree のパス>` と `<英字>` は `pjp child new … --dry-run` の出力を写す
<!-- @host: devTracker -->
- 雛形はチケットを持たない形。Dev Tracker のチケットのあるホストでは、足し分の skill `pjp-hc-child-private` のとおりチケットの行を足す
<!-- @else -->
- 雛形はチケットを持たない形。`cc-pages` があれば、進め方に「`pjp-cc-pages-tracker` に沿い `cc-pages` (`status`/`new`/`link`) へ記録」を足す
<!-- @end -->
- 方針の承認 (ユーザーの CLAUDE.md の「方針を承認したら PR まで走り切る」の 1 回) は指揮役が持つ。ユーザーの指示が直す中身と PR までを
  言っていれば「方針はユーザーが指示済み」の行を残し、言っていなければ消す (子は案を書いて止まり、指揮役がユーザーに聞いて答えを送る)
- 同じ repo で並行に動いている PR・worktree があれば、触るファイルと一緒に「背景」に書く。ADR の番号は並行の PR が同じものを取るので、
  子は書く前に指揮役に番号を聞き、指揮役が順に割り当てる (置き場の repo の番号)
- 子の repo が public なら (`gh repo view <owner/repo> --json visibility`)、ユーザーが貼った素材 (スクショ・業務の文書・private な repo の
  中身) の語を依頼文に書き写さない。形 (画面の並び・表の列・処理の流れ) だけを伝え、語 (顧客・案件・社内の名前、画面のラベル、ファイルや
  パスの名前) は一般的な語に置き換え、原文の節の頭に「業務の語を一般的な語に置き換えた」と書く (子は依頼文の語を fixture・見本・PR に使う)。
  置き換えると作業にならないなら、立てる前にユーザーに聞く
- 「public な repo へ出すとき」の節は、public な子にだけ残す。CLI が claude でない子では、その節の hook の行を消す
- 「この子は <レベル> (model …・effort …) で立てた」の理由は、既定 (`L2 (standard)`) なら「既定」。進め方の「依頼に無い設計や調べもの…」の行は、`L4 (top)` で立てた子では消す
- 子のマシンで確かめられない所 (Windows でしか見られないなど) があれば、報告の形に「<マシン> での確かめ: <指揮役が流す手順>」を足す
- Claude in Chrome を使わせる子は、`references/chrome.md` の「依頼の雛形」のとおり (PR を出す子なら、下の雛形にその Chrome の行を足す)

```text
<今の会話の repo> の会話から、ユーザーの指示を渡します。
この worktree (<worktree のパス>) の repo (<owner/repo>) で <やること> をし、PR を 1 本出してください (merge はしない。例外は「しないこと」の 1 行目)。
この依頼は、<ハブのマシン> の hc の端末 (この端末の hc の親) にいる指揮役の <エージェント> が送っています。ユーザーは指揮役と話しています。指揮役はこの子を「子 <英字>」と呼びます。
この子は <レベル> (model <model>・effort <effort>) で立てた (<理由>)。

## ユーザーの指示 (原文)
> <原文>

背景: <なぜこの repo を触るのか。今の会話で決まったこと・分かったこと。並行に動いている PR・worktree と触るファイル>

## やること
- <具体的に>

## 進め方
- この repo の CLAUDE.md・README の決まりに従う。merge の後にすること (docs の sync・反映の手順など) が決まっていないかも、CLAUDE.md・README・skill (.claude/skills/)・docs で確かめる。あれば報告の「merge の後にすること」に、この子が worktree でするもの (merge の後に fetch し、git switch --detach origin/main で合わせてから流す) と、ユーザーが手元の checkout でするもの (pull・setup --update など) に分けて書く。するのは、指揮役が merge を伝えて頼んでから
- 方針はユーザーが指示済みなので、承認の往復と spec を挟まずに PR まで進めてよい。細かいことは自分で決め、PR の本文に並べる (この repo の CLAUDE.md が PR の本文に書くものを決めていれば、それに従う。dotfiles なら、自分で決めたことは dotfiles-private の文書の PR の本文に並べる)
- ユーザーに決めてもらうことが出たら、AskUserQuestion は使わず、質問と選択肢 (推奨を先頭に、理由つき) を書いてターンを終える。指揮役がユーザーに聞いて、答えをここへ送る
- 依頼に無い設計や調べものが要ると分かったら、そこで止まり、そう書いてターンを終える。指揮役が性能レベルを上げる
- 裏の subagent や CI を待つためにターンを終えるときは、最初の行に「作業中」と書く
- 終わった・止まった・ユーザーに聞くことが出た・PR を出したときは、最後の発言に書いたうえで、pjp child report "子 <英字>: <要旨>" で指揮役に 1 行で知らせる (pjp が無ければ hc send "$(hc get "$HC_TERMINAL_ID" --json | jq -r .parent)" "子 <英字>: <要旨>"。pjp child report が断ったら hc send で送り直さず、断った文に従う)

## public な repo へ出すとき
- 試験の fixture・見本・PR の画像と本文・commit の message・branch の名前には、一般的な架空の語だけを使う。業務から来たかもしれない語 (この依頼にある固有の名前、ユーザーの素材にありそうな語) を使いたくなったら、PR を出す前に止まり、質問として書いてターンを終える
- 各 push の前に必ずローカルで、業務語・private 情報・秘密・チケット ID や URL が混入していないかの語彙・秘密チェックを行う。それ以外の自動テスト (特に重い E2E やフルスイート) は、対象 repo の CI 上で同じテストが走るなら、ローカルでの完走を待たず push・PR 作成して CI に任せてよい
- 不要な細かい push は避け、commit は手元に積んで PR を出すとき (と CI やレビューの直しを出すとき) にまとめて push する。push と gh は別々のコマンドで打ち、commit を作る・branch を動かす・本文のファイルを書くコマンドとも同じコマンドに並べない (並べると、hook が中身を確かめられずに止める)
- hook (public-vocab-guard) に止められたら、AskUserQuestion は使わず、「今回 public 語彙の検査をするか」を質問と選択肢 (検査する (推奨。skill pjp-public-vocab-check)・今回はしない) で書いてターンを終える。コマンドの頭の PJP_PUBLIC_VOCAB=skip は「しない」と、allow は禁止語も出してよいと、指揮役からユーザーの答えが届いたときだけ付ける

## しないこと
- merge (ユーザーの CLAUDE.md かこの repo の CLAUDE.md が、出したらすぐ merge すると決めた PR は除く。その決まりどおり merge し、報告の PR の行に merge したと書く)・main への push・この worktree の外 (main の checkout・ほかの worktree) を触る・新しい worktree を作る・git stash (この repo の CLAUDE.md が決めた文書の置き場の repo (dotfiles の dotfiles-private) に文書を書くための worktree は除く)
- bash -c '…' で包んだコマンド (bypass でも許可の確認が出て、答えが無いと約 2 分で自動的に拒否される。込み入った処理は script ファイルにして bash <file>)
- public な repo の branch・PR・commit に、private な repo の名前・PR の URL・commit の SHA を書く (この repo の CLAUDE.md や README がもう名前を出している private な repo (dotfiles の dotfiles-private) の名前と、その中の文書のパスは書いてよい。PR の URL・SHA は書かない)。PR を出した後に branch を改名する (GitHub で改名すると、その branch を head にする PR は閉じる。branch 名は PR を出す前に決める)
- public な repo の PR のタイトル・commit の message に、ほかの repo の issue・PR・commit への参照 (owner/repo#番号・URL) を書く (backquote で囲んでも参照先の timeline に跡が残り、後から直しても消えない)。PR の本文とコメントでは backquote で囲む
- 別の repo を触る必要に気づいても、自分の判断では子を立てない。報告に書いて止まる (別の repo を触るよう明示的に頼まれたとき (ユーザーがこの会話に直接頼んだときなど) だけ、pjp-hc-child の手順で立ててよい。そのときは報告にも書く)。この repo の CLAUDE.md が決めた文書の置き場の repo に、この作業の文書を書いて PR を出すのは、別の repo を触るのに数えず、止まらずに自分でやる
- ユーザーの Windows の画面 (herdr-app) と、ユーザーの hc の session の状態を変えるコマンドを打つ (hc の振る舞いを試すなら、自分専用の HC_SESSION と一時ディレクトリで立てた hc で)。上の pjp child report (か hc send) による指揮役への知らせだけは打ってよい

## 終わったら
最後に、この形で書いて止まる:
## 報告 子 <英字>
- PR: <URL>
- 自分で決めたこと: <箇条書き>
- merge の後にすること: <誰が何をするか (この子が worktree でする / ユーザーが手元でする)。無ければ「なし」>
- 立てた子: <この会話から立てた子ごとに、英字と端末・worktree のパス・PR の URL・片付けたか。無ければ「なし」>
- effort の手応え: <足りない (考えが足りず詰まった・やり直した) / ちょうど / 多すぎ (低くても同じ PR になったと思う)> と一言 (使用 model・effort。claude の子は echo $CLAUDE_EFFORT の出力も)
- 気になっていること: <あれば>
```
