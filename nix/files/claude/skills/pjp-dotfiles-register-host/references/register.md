# まだ登録していない PC を登録する (手順 1・2)

まだ dotfiles-private に登録していない PC を登録するときに読む。`<p>` などの前提と確認の関門は `SKILL.md`。手順 3〜5 も `SKILL.md`、
merge のあとは `references/after-merge.md`。

## はじめにユーザーへ伝える

登録は 2 段で、**2 段目までやらないと `--host` の付け忘れは直らない**。最初にこれを伝えてから始める。

1. dotfiles-private に `nix/hosts/<名前>.nix` を足す PR (この登録で世代の中身が変わらないことを比べてから)
2. PR の merge のあと、この PC の `~/dotfiles/flake.nix` に clone の `nix/` を読ませる

登録も `~/dotfiles/flake.nix` の `tmp` も無い PC では、setup は対象ホストを推測せずに止まる。2 段目を済ませるまでは `--host <型>`
(`<user>@<system>`) で当てる。型には WSL・1Password の署名・Dev Tracker などの PC の値が無く、当て続けるとそれら (WSL の ssh の
ラッパー・署名・exe-exec-trace の unit など) が外れるので、使う PC はすぐ登録する。

## 1. 調べる (その PC)

`bash <p> inspect` を読む。

- **ホストの名前**: ファイル名になる。setup はこの名前を探すので、別の名前にしない
- **この PC のホスト**: 「ある」なら登録済み。`SKILL.md` の「既に登録した PC」へ
- **shared/**: 登録すると、ホストのファイルの値に加えてこの値が当たる。確認で書く (compare が「shared/ が足す値」として出す)
- **setup が --host なしで選ぶホスト**: 登録していない PC では「決まらない」か、`~/dotfiles/flake.nix` に足した `tmp` か、新しい WSL の PC の `initial`
- **WSL**: Windows のユーザー名。下書きの `wsl.windowsUserName` と合うか (型を元にすると、下書きに `wsl` が無い)
- **local の行 (前の雛形)**: dotfiles の option の外の行 (`programs.*` など) は下書きに入らない
- **一致するホスト**: 今の世代と outPath が一致したホスト。これを元にする (`--base`)。新しい PC で 1 回目を型で当てたならその型、
  `--initial` で当てたなら `initial`

### 一致するホストが無いとき

本体が最後の switch から進んだ・別の本体で switch したときに出る (「lock を … 張り直して評価した」と出ていれば、一致しないのは
想定どおり)。元にするホストを黙って決めず (setup が選ぶホストや型で進めない)、候補を並べてユーザーに確かめる。署名の有無などで値が変わる。

- その PC について前に決めた値 (チケットの決定・登録の依頼・設計の spec) があれば、推奨の根拠にする。今の世代と違うなら、その違い
  (例: 署名が外れる) を確認で書く
- 候補は型と `tmp` (今の本体に無いホストで当てていた PC は `references/removed-base.md`)。手がかり: 今の世代
  (`readlink -f ~/.local/state/nix/profiles/home-manager`) と前の世代 (`~/.local/state/nix/profiles/home-manager-<n>-link`) の
  `home-files/.config/git/config` の署名 (`gpgSign`)、ローカル flake の値が当たっているか (cc-pages の port など)。今の世代がどの候補の形かを
  確かめるなら、compare の作業場所 (`--out`) の `old/` で候補の `config.xdg.configFile."git/config".text` を `nix eval --raw` し、世代の
  `home-files/.config/git/config` と `diff` する
- 候補ごとに下書きを描いて比べ (置き場所は `draft/<候補>/`・`preview/<候補>/` のように分ける)、ホストの問いと下書きの確認を 1 回に
  まとめてよい。推す候補が今の世代の形と違うなら、`compare --base <今の世代の形の候補> --private <推す候補の preview>` の
  `config.dotfiles` の違いが「登録で今の世代から変わる値」になる

## 2. 下書きを描いて確かめる (その PC)

1. `bash <p> draft --base <元のホスト> --out <scratchpad>/draft/<名前>.nix` (手で一から書かない)
2. 読む: 値 (`mkHome` の引数と `modules`)・`# TODO:` の行 (値を書き出せなかった option)・頭のコメントの notes (dotfiles の外の local の行。
   要るなら `modules` に足す、要らないなら消す。どちらかはユーザーに聞く)。既定と同じ値を明示した行 (例: `gitViaGh.enable = true`) も
   描かれる。書いた意図はユーザーにしか分からないので消さない
3. 型を元にしたとき (新しい PC) は下の「型を元にする登録」、`initial` を元にしたとき (新しい WSL の PC) は「initial を元にする登録」で値を足す
4. 確認の前に比べる (書くのは scratchpad だけ。clone は読むだけ): `<scratchpad>/preview/nix/hosts/<名前>.nix` に下書きを写し、inspect の
   「shared/」に module があれば clone の `nix/shared/` も写して (登録すると当たる値を compare に出させる)、比べる。読み方は `SKILL.md` の手順 4 の表

   ```sh
   mkdir -p <scratchpad>/preview/nix/shared && cp -R <clone>/nix/shared/. <scratchpad>/preview/nix/shared/
   bash <p> compare --base <元のホスト> --private <scratchpad>/preview
   ```
5. 下の「確認の形 (登録)」で出し、答えが来るまで次へ進まない

### 型を元にする登録 (新しい PC)

型には PC の値が無いので、下書きは `username`・`system` (と、前の雛形の `local` の値) だけになる。そのまま登録せず、その PC で要る値を足す。
どれを入れるかは推奨と理由を添えてユーザーに聞く (足した分だけ compare は 1 になる。それで正しい)。

| 値 | 足すとき |
| --- | --- |
| `group = "minimum";` と、使う道具の行 | どの PC も `"minimum"` にし、使う道具を 1 つずつ聞いて足す (`minimum` では基本の道具のほかは off): `claude.enable`・`privateSkills.enable`・`modules` の `dotfiles.herdrCore.enable` (Linux)・`dotfiles.ccPages.enable`・`dotfiles.ntn.enable`・`dotfiles.git.identity.enable` など。個人の開発用の PC の目安は、本体の `nix/README.md`「前のグループから移す」の `personal` の行。道具を全部入れてよい PC だけ `"all"` (`"almost"` との違いは Windows の道具だけで、Linux 側は同じ)。道具の一覧は `nix/groups.md` |
| `wsl = { enable = true; windowsUserName = "<inspect の値>"; };` | WSL の PC (inspect の「WSL: はい」) |
| `wsl.exeExecTrace.enable = true;` | WSL の PC で、.exe の起動を記録する (setup が sudo を呼ぶ) か聞く |
| `wsl.mtuGuard.enable = true;` | WSL の PC で、VPN をつないでいる間に小さい通信は通るのに大きな送信 (Claude Code の API など) だけが止まるか聞く (PMTU ブラックホール)。eth0 の MTU を上限 (`wsl.mtuGuard.maxMtu`。既定 1350) まで下げ続ける。setup が sudo を呼ぶ |
| `onePassword.enable = true;` | 1Password で git の署名をする PC か聞く (WSL なら Windows 側の 1Password。`windowsUserName` が要る) |
| `devTracker.enable = true;` | Notion Dev Tracker を使う PC。`claude.enable`・`privateSkills.enable` (無いと評価で止まる) と `notion.profile` も足す |
| `notion.profile = "personal";` など | Notion へ書く skill を使う PC (`"personal"` / `"work"`) |

- ほかの値 (`agents.gitViaGh`・`notion.routes`・`agents.videoOffer.autoStart`・`modules` の `dotfiles.ccPages.port` など) は、ユーザーが望んだときだけ。
  例と説明は本体の `nix/scripts/setup-local-flake.sh` の `tmp` の例にある
- Windows の道具 (Claude Code・herdr-app・ntn など) はここに書かず、Windows のホストの値の `[tools]` に書く (pjp-dotfiles-register-win-host)
- `wsl.windowsFiles` の行が下書き・元のホストにあれば消す (やめた。書いても何もせず、switch のたびに警告が出る)
- dotfiles-private を読めない PC は登録しない (`~/dotfiles/flake.nix` の `tmp` に値を書く。本体の `nix/README.md`「登録簿に載せずにマシンを足す」)

### initial を元にする登録 (新しい WSL の PC)

`initial` (`setup-local-flake.sh --initial` が書く。本体の `nix/README.md`「新しい WSL の PC」) は、WSL の側の道具を入れるための踏み台。
下書きには WSL の値と、minimum に足す道具 (Claude Code 一式・claude-skills・herdr-core・cc-pages・ntn・git の名前とメール) が出るので、要らない
道具の行を外し、残りを上の表から足す (`wsl.exeExecTrace`・`wsl.mtuGuard`・`onePassword`・Dev Tracker・Notion の宛先)。この段では
1Password の SSH agent を有効にしてあるはずなので、`onePassword.enable = true;` を推奨に挙げる。足した分だけ compare は 1 になる (それで正しい)。

グループの行が無い `initial` (前の版の `--initial` が書いたもの) は、`minimum` に縮んで Claude Code まわりが入っていない。登録の前に
`setup-local-flake.sh --force --initial` で作り直してから元にする。

## 確認の形 (登録)

手順 3 の前に、この順で出す。

1. 何をするか: dotfiles-private に `nix/hosts/<名前>.nix` を足す PR を出す。merge のあとローカル flake を移すまで、setup はまだそのホストを選ばない
2. 元にしたホストと、そう決めた理由 (今の世代と一致した・前に決めた値・一致しないので推した、など)
3. 下書きの全文
4. compare の結果 (scratchpad の写しで比べた値)。登録で変わる所・変わらない所: 署名 (`onePassword`)・Notion の宛先 (`notion.profile`)・
   Dev Tracker・cc-pages の port・WSL の値。型を元にして足した値は、変わる所として並べる。shared/ が足す値も、登録でこの PC に当たる値として
   並べる (登録した全 PC に効く値で、ホストのファイルには書かない)。2 段目のあとに `--host <型>` で当てると、値は登録したファイルではなく
   本体の既定から来る (Dev Tracker も off。shared/ の値も当たらない。setup は警告するだけ) ことも書く
5. notes (前の雛形の `local` の、dotfiles の外の行) と `# TODO:` の行をどうするか
6. 問い: 「この内容で dotfiles-private に登録してよいですか」(残る判断は、推奨と理由を添えて選択肢ごとに)
