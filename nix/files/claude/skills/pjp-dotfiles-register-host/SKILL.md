---
name: pjp-dotfiles-register-host
description: この PC (Linux / macOS / WSL) の home-manager のホストを、dotfiles-private の nix/hosts/<user>@<hostname>.nix に
  登録するとき・登録した値を直すとき (設定グループ (group) を変える・道具の switch を足す・外すときも) に使う。「この PC を
  dotfiles-private に登録して」「--host を付け忘れる」「PC ごとに ~/dotfiles/flake.nix を切り替えるのが面倒」「ホストの値を private に
  置きたい」「この PC に Claude Code (や herdr-core・ntn など) を足して」「この PC のグループを minimum (か all) にして」と言われたとき、setup が「dotfiles-private に、この PC の
  ホスト … があります」「この PC は dotfiles-private に … として登録されていますが」「dotfiles-private のこの PC のホストの要約
  (docs/hosts/nix/<ホスト>.md と HTML 版) が今の設定と違います / がありません」と知らせたとき、ホストの要約 (dotfiles-private の
  docs/hosts/ の md と図の HTML 版。win/hosts/ の Windows のホストの分も) を出し直すとき、登録の PR が merge されて ~/dotfiles/flake.nix を
  仕上げるとき、新しい PC を登録するときに読む。machine (PC・VM・WSL) を足す・外す・作り直すときは、ここと一緒に
  pjp-machine-add-remove (一緒に直すものの表) をなぞる。
  ローカル flake を今の雛形へ移すだけの話は skill pjp-dotfiles-apply-all の references/local-flake-migrate.md の側。
  Windows のホストの値 (win/hosts/*.toml) を手元の host.toml から移す・直すのは pjp-dotfiles-register-win-host の側。
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-register-host

その PC のホストの定義と値の全部を、private な dotfiles-private の `nix/hosts/<user>@<短い hostname>.nix` に 1 PC 1 ファイルで
置く (dotfiles の ADR 026)。ローカル flake の雛形がその clone の `nix/` を読み、setup は `--host` なしでそのホストを選ぶ。
ローカル flake の値はそのホストに当たらない (ファイルが値の全部を持つ。前の雛形の `local` も当たらない)。

dotfiles-private の `nix/shared/*.nix` (登録した全ホストに足す module。mise の遅延の上書きなど。dotfiles の ADR 030) は、ホストの
ファイルの外の値。登録するとこの PC にも当たるが、ホストのファイルには書かない。`draft` と `compare` は shared/ を外して扱い、
shared/ が足す値は compare が別に出す (dotfiles の ADR 031)。

段階 3 (dotfiles の ADR 027) のあとは、setup は対象ホストを推測しない。公開の登録簿には型 (`<user>@<system>`) と `sandbox` しか無く、
登録も `~/dotfiles/flake.nix` の `tmp` も無い PC では、setup は止まって選べる道を出す。登録の前の 1 回は `--host <型>` で当てる
(型には WSL・1Password の署名・Dev Tracker などの PC の値が無い。WSL や 1Password を使う PC では、当て続けるとそれらが外れる
(WSL の ssh のラッパー・署名・exe-exec-trace の unit など) ので、すぐ登録する)。

dotfiles-private の `docs/hosts/` には、ホストの要約 (設定グループ・道具の on/off と、その値がどこで決まったか。dotfiles の ADR 057・
ADR 093・ADR 109) を置く: ホストごとの `nix/<名前>.md` と図の HTML 版 `nix/html/<名前>.html` (グループの入れ子の領域・道具の箱・ホストの囲みの線)、
Windows のホスト (`win/hosts/<ユーザー>@<PC>.toml`) の `win/<名前>.md` と HTML 版、全ホストの入口 `README.md` と `html/hosts.html`。
どれも生成物で、**ホストのファイル (`nix/hosts/` の `.nix`・`win/hosts/` の `.toml`) を足す・直すときは、同じ PR で出し直す** (下の手順 3。Nix の無い Windows の AI が出す PR では、CI が出し直す)。
本体の変更 (グループの表・既定・図の作り) でも古くなるので、setup は switch のたびにこの PC の `docs/hosts/nix/<名前>.md` と HTML 版を比べ、
違えば警告のまとめに出す (そのときは下の「要約だけを出し直す」)。md の 3 行目の「📝 [Notion で開く](…)」の行は、`docs/` を Notion に写す
道具が書くもので、`summaries` は残して書き直す (比べるときは外す)。

dotfiles-private の PR では、CI (workflow `host-summaries`。self-hosted の runner) もホストのファイルの変更を見て `summaries` を流し、
要約が古ければ PR の branch に commit を足す (dotfiles-private の ADR 145)。Nix の無い Windows の AI が出した登録の PR のためのもので、
Nix のある会話は今までどおり同じ PR で出し直す (CI は出し忘れを拾う)。Notion への写しは CI ではせず、merge の後に docs-notion の sync を流す。

決まった処理 (名前・調べる・下書き・比べる・要約) は本体の `nix/scripts/private-host.sh` が持つ。この skill は手順・判断・確認の取り方を教える。

## Windows のホスト

Windows の runner が読むホストの値 (dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml`) を、その PC の手元の
`%USERPROFILE%\.config\dotfiles\host.toml` から移す・直すのは、公開の skill `pjp-dotfiles-register-win-host` (Windows の AI に配る。
Nix の要らない手順だけ)。この skill の手順 (inspect・draft・compare・ローカル flake) は `nix/hosts/` のホストのもので、Windows の
ホストには使わない。この skill が Windows のホストで受け持つのは、要約を出し直すこと (下の「要約だけを出し直す」。CI が動かないときの代わり) だけ。

## machine を足す・外す・作り直すとき

ホストのファイルは、machine にまつわる置き場の 1 つにすぎない。machine (PC・VM・WSL・hc の machine) を足す・外す・作り直すときは、
claude-skills の skill `pjp-machine-add-remove` を読み、その表 (ssh の接続先・hc の machine・定期の一覧・ホストの宣言・台帳など、
一緒に直すもの) を上から順になぞる。この skill はその表の「dotfiles-private のホスト」の行を受け持つ。

- 足す: ホストのファイルに、その machine に置く token の宣言も書く (Notion の API キーの `claude.notion.tokens`、claude の
  setup-token の token の `claude.tokens`。素の claude を token で起こすなら `default`、既定のアカウントを token で起こすなら `personal`・`work`)。
  同じ token を置くほかのホストと同じ呼び名・参照にする
- 外す: ホストのファイルを消す PR で、その machine にあった token の宣言も消える。同じ token (同じ呼び名・参照) をほかのホストにも
  置いているなら、回す (作り直す) かをユーザーに聞く (外した machine に token が残っているかもしれない)
- 作り直す: 新しい machine では set-token を打ち直す (token のファイルと入れた時刻の控えは machine の中にある)。控えの時刻は貼り直した時に
  なり、token を出した時ではない。出してから日が経った token なら、同じ呼び名のほかのホストの行・1Password の項目の日付で数え、期限が
  近ければ貼り直さずに回す (dotfiles の `nix/README.md`「棚卸し (claude-account audit)」)
- `pjp-machine-add-remove` が skill の一覧に無いマシンでは、この節の 3 行と、dotfiles の `nix/README.md`「新規マシンの手順」に従う

## はじめにユーザーへ伝える

登録は 2 段で、**2 段目までやらないと `--host` の付け忘れは直らない**。最初にこれを伝えてから始める。

1. dotfiles-private に `nix/hosts/<名前>.nix` を足す PR (この登録で世代の中身が変わらないことを比べてから)
2. PR の merge のあと、この PC の `~/dotfiles/flake.nix` を今の雛形へ移す (dotfiles-private の入力が clone の `nix/` を指す)

dotfiles 本体が ADR 026 の版 (`nix/scripts/private-host.sh` と `lib.privateHosts` がある) であることも要る。無ければ先に本体を新しくする。
2 段目を済ませるまで、`--host` なしの setup はこの PC のホストを選べない (段階 3 のあとは止まる。それまでは `--host <型>` で当てる)。

## 書く前に必ず確認を取る

関門は 2 つ。どちらも「登録して」「さっとやって」と頼まれていても同じ (頼まれたのは登録で、何が変わるかはまだ見せていない)。

| 関門 | 見せるもの |
| --- | --- |
| dotfiles-private の作業ツリーに書く前 | 下の「確認の形 (登録)」 |
| `~/dotfiles/flake.nix` を書き換える前 | 下の「確認の形 (merge のあと)」 |

下書きは scratchpad に描き、比べるのも scratchpad の写しで先にできる。dotfiles-private の作業ツリーには、確認の答えが来てから置く。

## どの会話が何をするか

| 手順 | する会話 |
| --- | --- |
| 1 調べる・2 下書きと確認 | その PC の会話 (今の世代とローカル flake はその PC にしか無い。読むだけ) |
| 3 書く・4 比べる・5 PR | dotfiles-private の worktree の会話。今の会話が集約ハブ (`~/h`) や別の repo なら、pjp-hc-child の手順で dotfiles-private の子に、確かめた下書きと元にしたホストを渡して任せる |
| 6 merge のあとのローカル flake | その PC の会話 (repo の外のユーザーのファイル) |

## 前提

- `<p>` は ADR 026 以降の本体の `nix/scripts/private-host.sh` のフルパス。`bash <p> <コマンド>` で流す (Bash tool はシェルの変数を
  次の呼び出しへ持ち越さない)。`draft` と `compare` が評価する本体は、どちらも既定でこの script の repo の `nix/` (ローカル flake が
  別の本体を指していても揃える)
- **比べる間、本体の checkout を動かさない** (pull・編集・別の作業の commit)。`path:` の入力は narHash で lock されるので、途中で
  変わると比べ方がずれる。動きうるなら、`git -C <本体> status` で commit していない変更が無いことを見てから
  `git -C <本体> archive HEAD nix | tar -x -C <scratchpad>/body` で写し、その `<scratchpad>/body/nix/scripts/private-host.sh` を
  `<p>` にする (draft・compare とも)。写しが効くのは private-host.sh だけ (local-flake-migrate.sh は git の履歴とローカル flake の本体を使う)
- 作業場所・下書きは Claude の scratchpad に作る。`~/dotfiles` と dotfiles-private の main の clone (setup が取る場所) には書かない
- 秘密 (API キー・トークン) を書かない (`~/.config/pjp/env` のもの)。dotfiles-private の `nix/` は誰でも読める `/nix/store` に入る
- private の値 (hostname・Windows のユーザー名・option の値) を public の repo (dotfiles の文書・テスト・skill・PR の本文) に書かない
- PR を出すなら、その会話のチケットに結ぶ (pjp-dev-tracker。dotfiles-private の repo の行)
- **元にするホストが段階 3 で公開の登録簿から消えた PC** (`pollenjp@wsl`・`pollenjp@wsl-no-1password`・`pollenjp@laptop` で当てていた、
  まだ登録していない PC): 今の本体ではそのホストを評価できない (draft が 3)。消す前の本体を写し、その `nix/` を draft と compare の
  `--nix-dir` に渡す。merge のあとの比べ直し (手順 6 の 2) も同じ写しで行う

  ```sh
  # 段階 3 を main に入れた merge の 1 つ目の親 (main の、段階 3 の直前。まだ実機の行がある)
  rev=$(git -C <本体> log -1 --first-parent --diff-merges=first-parent --format=%H -S'"pollenjp@wsl" = mkHome' -- nix/hosts/default.nix)^1
  mkdir -p <scratchpad>/pre-stage3 && git -C <本体> archive "${rev}" nix | tar -x -C <scratchpad>/pre-stage3
  bash <p> draft --base pollenjp@wsl --nix-dir <scratchpad>/pre-stage3/nix --out <scratchpad>/draft/<名前>.nix
  ```

  (`--first-parent --diff-merges=first-parent` が要る。無いと merge の中の commit を引き、その 1 つ前は段階 3 の途中の版になる)

  写しの本体は Dev Tracker の既定が true (今は false)。前の雛形の `local` が `devTracker.enable` を書いていれば下書きに出るが、書いて
  いなかった PC (`local` の無いさらに前の雛形など) では下書きに出ず、登録すると黙って off になる。`grep -c 'タスク管理' ~/.claude/CLAUDE.md`
  が 1 以上 (今 Dev Tracker を使っている) なら、下書きに `claude.devTracker.enable = true;` があるかを確かめ、無ければ足す

## 手順

### 1. 調べる (その PC)

`bash <p> inspect` を読む。

- **ホストの名前** (`<user>@<短い hostname>`): ファイル名になる。setup はこの名前を探すので、別の名前にしない
- **この PC のホスト**: 「ある」なら登録済み。下の「既に登録した PC」へ
- **shared/ (登録した全ホストに足す module)**: 登録すると、ホストのファイルの値に加えてこの値が当たる。確認で書く (手順 4 の
  compare が「shared/ が足す値」として出す)
- **setup が --host なしで選ぶホスト**: 登録していない PC では「決まらない (setup は止まる)」か、`~/dotfiles/flake.nix` に足した `tmp`
  か、`setup-local-flake.sh --initial` が書いた初期用のホスト `initial` (新しい WSL の PC)
- **一致するホスト**: 今の世代と outPath が一致したホスト。これを元にする (`--base`)。新しい PC で 1 回目を型で当てたなら、その型。
  新しい WSL の PC を `--initial` で当てたなら `initial`
- **一致するホストが無い** (本体が最後の switch から進んだ・別の本体で switch した。「lock を写しで張り直して評価した」と
  出ていれば、本体が変わっているので一致しないのは想定どおり): 元にするホストを黙って決めない。
  - その PC について前に決めた値 (チケットの決定・登録の依頼・設計の spec。最初の登録は dotfiles の ADR 026 からリンクした spec) が
    あれば、それを推奨の根拠にする。今の世代と違うなら、その違い (例: 署名が外れる) を確認で書く
  - 手がかり: 今の世代 (`readlink -f ~/.local/state/nix/profiles/home-manager`) と前の世代
    (`~/.local/state/nix/profiles/home-manager-<n>-link`) の `home-files/.config/git/config` の署名 (`gpgSign`)、ローカル flake の値 (前の
    雛形の `local`・`tmp`) が当たっているか (cc-pages の port など)。値の違う候補を並べる (今の登録簿は型だけなので、候補は型と
    `tmp`。段階 3 の前に当てていたホストなら、上の「前提」の写しの本体の `pollenjp@laptop` (署名あり) と `pollenjp@x86_64-linux`
    (署名なし) など)。
    今の世代がどの候補の形かを確かめるなら、compare の作業場所 (`--out`) の `old/` で候補の
    `config.xdg.configFile."git/config".text` を `nix eval --raw` し、世代の `home-files/.config/git/config` と `diff` する
  - 候補ごとに下書きを描いて比べ (手順 2。置き場所は `draft/<候補>/`・`preview/<候補>/` のように分ける)、ホストの問いと下書きの確認を
    1 回にまとめてよい。推す候補が今の世代の形と違うなら、`compare --base <今の世代の形の候補> --private <推す候補の preview>` の
    `config.dotfiles` の違いが「登録で今の世代から変わる値」になる
- **WSL**: Windows のユーザー名。下書きの `wsl.windowsUserName` と合うか (型を元にすると下書きに `wsl` が無い。下の「型を元にする」)
- **local の行 (前の雛形)**: dotfiles の option の外の行 (`programs.*` など) は下書きに入らない。今の雛形なら「local: 無い」

### 2. 下書きを描いて確かめる (その PC)

1. `bash <p> draft --base <元のホスト> --out <scratchpad>/draft/<名前>.nix`
   (元のホストが段階 3 で消えたなら `--nix-dir <scratchpad>/pre-stage3/nix`。「前提」)
2. 読む: 値 (`mkHome` の引数と `modules`)・`# TODO:` の行 (値を書き出せなかった option)・頭のコメントの notes (dotfiles の外の local の
   行。要るなら `modules` に足す、要らないなら消す。どちらかはユーザーに聞く)。既定と同じ値を明示した行 (例: `gitViaGh.enable = true`)
   も描かれる。書いた意図はユーザーにしか分からないので消さない
3. 確認の前に比べる (書くのは scratchpad だけ): `<scratchpad>/preview/nix/hosts/<名前>.nix` に下書きを写す。inspect の「shared/」に
   module があれば、clone の `nix/shared/` も写す (`mkdir -p <scratchpad>/preview/nix/shared && cp -R <clone>/nix/shared/. <scratchpad>/preview/nix/shared/`。
   登録すると当たる値を compare に出させる。clone は読むだけ)。`bash <p> compare --base <元のホスト> --private <scratchpad>/preview`。
   読み方は手順 4 の表
4. 初めての登録 (dotfiles-private の README に `nix/hosts/` が無い) なら、README に足す行と節の下書きも作る (何を置くか・`/nix/store` に
   入ること・登録はこの skill で)
5. 型を元にしたとき (新しい PC) は、下の「型を元にする登録」で、`initial` を元にしたとき (新しい WSL の PC) は、下の「initial を元に
   する登録」で値を足してから確認に進む
6. 「確認の形 (登録)」で出し、答えが来るまで次へ進まない

#### 型を元にする登録 (新しい PC)

型 (`<user>@<system>`) には PC の値が無いので、下書きは `username`・`system` (と、前の雛形の `local` の値) だけになる。その PC で要る値を
足す。どれを入れるかは推奨と理由を添えてユーザーに聞く (足した分だけ、compare は 1 になる。それで正しい)。

| 値 | 足すとき |
| --- | --- |
| `group = "minimum";` と、使う道具の行 | グループは道具の集合 (dotfiles の ADR 109)。どの PC も `"minimum"` にして、使う道具を 1 つずつ聞いて足す: `claude.enable`・`claude.privateSkills.enable` (Dev Tracker に要る)・`modules` の `dotfiles.herdrCore.enable` (Linux)・`dotfiles.ccPages.enable`・`dotfiles.ntn.enable`・`dotfiles.git.identity.enable` など (Windows の道具 (Claude Code・herdr-app・ntn など) はここに書かず、Windows のホストの値の `[tools]` に書く。pjp-dotfiles-register-win-host。個人の開発用の PC なら、本体の `nix/README.md`「前のグループから移す」の personal の行が目安)。道具を全部入れてよい PC だけ `"all"`（Windows の `all` だけの道具 `windowsCuaDriver`・`windowsPjpd` を外すなら `"almost"`。Linux 側は `"all"` と同じ）。dotfiles-private を読めない PC は登録しない (`~/dotfiles/flake.nix` の `tmp`)。本体の `nix/README.md`「設定グループ」・`nix/groups.md` |
| `wsl = { enable = true; windowsUserName = "<inspect の値>"; };` | WSL の PC (inspect の「WSL: はい」)。Windows のユーザー名は inspect が出す |
| `wsl.exeExecTrace.enable = true;` | WSL の PC で、.exe の起動を記録する (ADR 012。setup が sudo を呼ぶ) か聞く。`wsl.windowsFiles` (WSL から win/ を配る仕組みと Windows の道具の switch) はやめたので書かない。下書き・元のホストにあれば行を消す (書いても何もせず、switch のたびに消すよう警告が出る。本体の `nix/README.md`「Windows 側のファイルを配る」) |
| `wsl.mtuGuard.enable = true;` | WSL の PC で、VPN をつないでいる間に小さい通信は通るのに大きな送信 (Claude Code の API など) だけが止まる (PMTU ブラックホール) か聞く。eth0 の MTU を上限 (`wsl.mtuGuard.maxMtu`。既定 1350) まで下げ続ける。setup が sudo を呼ぶ |
| `onePassword.enable = true;` | 1Password で git の署名をする PC か聞く (WSL なら Windows 側の 1Password。`windowsUserName` が要る) |
| `claude.devTracker.enable = true;` | Notion Dev Tracker を使う PC (minimum では使わない)。使うなら `claude.enable`・`claude.privateSkills.enable` と `claude.notion.profile` も |
| `claude.notion.profile = "personal";` など | Notion へ書く skill を使う PC (`"personal"` / `"work"`) |

ほかの値 (`gitViaGh`・`notion.routes`・`videoOffer.autoStart`・`modules` の `dotfiles.ccPages.port` など) は、ユーザーが望んだときだけ。
例と説明は dotfiles の雛形 (`setup-local-flake.sh`) の `tmp` の例にある。

#### initial を元にする登録 (新しい WSL の PC)

初期用のホスト `initial` (`setup-local-flake.sh --initial` が書く。dotfiles の `nix/README.md`「新しい WSL の PC」) は、SSH 鍵も gh の
ログインもまだの段で WSL の側の道具を入れるための踏み台で、値は `username`・`system`・`group = "minimum"`・`wsl.enable`・
`wsl.windowsUserName` と、minimum に足す道具 (Claude Code 一式・claude-skills・herdr-core・cc-pages・ntn・git の名前とメール) だけ
(前の版の `initial` には `wsl.windowsFiles` の行もある。下書きに出たら消す)。下書きにはこれらが出るので、要らない道具の
行を外し、残りを上の「型を元にする登録」の表から足す (`wsl.exeExecTrace`・`wsl.mtuGuard`・`onePassword`・Dev Tracker・Notion の宛先)。この段では 1Password の SSH agent を有効にしてあるはずなので、
`onePassword.enable = true;` を推奨に挙げる。足した分だけ compare は 1 になる (それで正しい)。

### 3. dotfiles-private に書く (dotfiles-private の worktree)

- setup が取る clone の main では branch を切らない・書かない (bootstrap-dotfiles-private は、未コミットの変更や upstream の無い branch では
  取得を飛ばす)。pjp-hc-child の子の worktree か、子を立てない会話なら
  `git -C <clone> worktree add <場所> -b <branch> origin/main`
- 確かめた下書きを `nix/hosts/<名前>.nix` に置く (頭のコメントは残す。merge のあと、元にしたホストをそこから引く)。README も確かめた形で
- **要約を出し直す**: 本体を dotfiles の origin/main にそろえて `summaries` を流す。本体の checkout が origin/main より古いと、ほかの
  ホストの新しい要約まで古い形に戻す。`git -C <本体> fetch origin` のあと `git -C <本体> archive origin/main nix | tar -x -C <scratchpad>/body`
  で写し、`bash <scratchpad>/body/nix/scripts/private-host.sh summaries --private <worktree> --nix-dir <scratchpad>/body/nix` (本体の
  option を足す PR と一緒に出すときだけ、その PR の branch の本体)。`docs/hosts/` の全ホストのページ (入口・`nix/<名前>.md`・
  `win/<名前>.md` と、それぞれの `html/`) を書き直す (作らなくなったページは消す)。書いたファイルを `git -C <worktree> diff` で見て、
  このホストの `docs/hosts/nix/<名前>.md` (グループ・ホストのファイルで決めた値・効かない道具) が下書きの意図と合うかを確かめる (図は
  `docs/hosts/nix/html/<名前>.html` をブラウザで開く)。ほかのホストのページも変わっていたら、本体の変更で古くなっていた分 (この PR に
  入れてよい。PR の本文にそう書く)。`--check` は書かずに違いだけを出す
- dotfiles-private の README の決まりで、ホストの値を直す PR では hostmap (`docs/architecture/hosts/`) も
  `python3 docs/architecture/hosts/hostmap/build.py --private-ref HEAD` で作り直す (本体の option を足した直後で、本体の origin/main に
  まだ無ければ `--dotfiles <本体の checkout> --dotfiles-ref <その branch>`)

### 4. 比べる (dotfiles-private の worktree)

`bash <p> compare --base <元のホスト> --private <worktree>` (ローカル flake はその PC の `~/dotfiles`。写しなら `--flake <写し>`)

| 終了コード | 意味 | すること |
| --- | --- | --- |
| 0 | 旧い形 (元のホスト。前の雛形なら + local) と登録したホストの drvPath が同じ | この登録で世代の中身は変わらない。次へ |
| 0 (「同じ (shared/ の値だけ違う)」) | shared/ を外すと同じ。ホストのファイルは元のホストの値を全部写せている | 次へ。元のホストが型・`tmp` なら、出力の「shared/ が足す値」は登録でこの PC に増える値なので、確認と PR の本文に書く。下書きには足さない |
| 1 | 違う (shared/ があれば、shared/ を外しても違う) | 出力の `config.dotfiles の違い` (shared/ があれば「旧い → shared/ を外した新しい形」。shared/ の値は別に出る) を読む。下書きの誤りなら直して比べ直す。ユーザーが値を変えると決めた違い (型を元にして値を足した、など) なら、PR の本文にそう書く |
| 2 | 使い方の誤り・登録のファイルが無い | 出力のとおり直す |
| 3 | 旧い形が評価できない | 今の local が今の本体と合わない (option の削除など)。`pjp-dotfiles-apply-all` の `references/local-flake-migrate.md` の「旧い flake が評価できないとき」。「shared/ (…) を外して評価した」と出ていれば、元の登録したホストのファイルが shared/ に頼っている (shared/ の module が宣言した option を使う、など) |
| 4 | 登録したホスト (shared/ を足した形) が評価できない | ファイルの誤り (構文・option の名前)、または list でない option を shared/ とホストのファイルの両方に書いた (片方を `lib.mkDefault` にするか、ホストのファイルから外す)。直して比べ直す |

「中身が同じ」は今の世代との一致では決めない (本体を進めると、skill を 1 つ足しただけでも世代が変わる)。出力の「参考: 今の世代 …」は参考。

- shared/ の値は、登録した全ホストに足す値でホストのファイルの外にある。compare は作業ツリーの `nix/shared/` に module があれば
  新しい形を shared/ を外しても評価し、ホストのファイルの違いと shared/ の値を分けて出す
- 「shared/ を外した新しい形を評価できない」と出たら、ホストのファイルが shared/ に頼っている (shared/ の module が宣言した option を
  使う、など)。そのときの違いは shared/ の値を含めて比べたものなので、冒頭の「shared/ の module: …」の行のファイルが足す値を除いて読む
- 元のホストが登録したホスト (値を直す・merge のあとに clone と比べ直す) なら、旧い形からもローカル flake の読む clone の shared/ を
  外し (出力の「旧い形 … は dotfiles-private に登録したホストなので」の行)、ホストのファイルどうしで比べる。この PC には clone の
  shared/ がもう当たっているので、shared/ の値は「増える値」ではない。compare は clone と作業ツリーの shared/ が同じかを出す:
  - 同じ: ホストのファイルも同じなら 0 で「世代の中身は変わらない」。違えば 1 で、違いの下に「shared/ は clone と作業ツリーで同じ」
  - 違う (clone が古い・作業ツリーの branch が古い、など): 「clone と作業ツリーの shared/ が違う」と作業ツリーの shared/ の値が出る。
    merge のあと clone を取ると、その違いの分も変わりうる。PR の本文には「この PR の差ではない」と添えて書く

### 5. commit・push・PR (dotfiles-private の worktree)

`nix/hosts/<名前>.nix` (と README)・出し直した要約 (`docs/hosts/` の md と HTML 版)・hostmap を commit して PR を出す。merge は
ユーザー。PR の本文に元にしたホストと compare の結果 (drvPath が同じ。「同じ (shared/ の値だけ違う)」なら、そう書いて shared/ が足す値を
並べる) を書く。グループや道具の switch を変えた (group を書いた・道具の行を足した、など) なら、要約の何が変わったかも書く。

### 6. merge のあと (その PC)

1. clone を新しくする: `~/dotfiles/setup --steps private-fetch` (取得して fast-forward するだけで、switch しない。確認なしで流してよい)
2. merge のあとの本体と clone で比べ直す: `bash <p> compare --base <元のホスト> --private <clone>` が 0 (「同じ (shared/ の値だけ
   違う)」も 0。型を元にして値を足したなら、足した分だけ 1)。元のホストは、登録したファイルの頭のコメント (「元にしたホスト: …」)
   にある。段階 3 で消えたホストなら、「前提」の写しの本体を `--nix-dir` に渡す
3. ローカル flake が clone の `nix/` を読む形にする (dotfiles-private の入力を stub から clone へ指し直す)。道は 2 つ:
   - **値を書き足していない雛形** (新しい PC で 1 回目に置いたまま。`tmp` もほかの行も足していない。`--initial` が書いた `initial`
     だけを足した雛形も): `<本体>/nix/scripts/setup-local-flake.sh --force`
     で作り直す (今の雛形で clone の `nix/` を読む。`initial` も外れる。退避は取らないので、`diff` で値が無いこと (`initial` なら、その
     塊だけが違うこと。WSL の PC で描いた雛形の tmp の例 (コメント) の `windowsUserName` の名前は値ではない) を見せて確認を取ってから。
     nixos-config の README の入れ直しの手順と同じ)。作り直したら 7 へ
   - **値を書き足したあと** (前の雛形の `local` に値がある・`tmp` を足した): `pjp-dotfiles-apply-all` の `references/local-flake-migrate.md` の手順 (prepare → 衝突 →
     compare)。prepare が dotfiles-private の入力を足す (指し直す)。この時点の compare で、登録簿のホストが全部「同じ」で、この PC の
     ホストが「dotfiles-private のホスト (…この PC のホスト)」と出ることを見る (移すこと自体は値を落としていない。前の雛形から今の雛形へ
     移すときに `local` の値が型のホストから外れる分は「違う」と出る。`pjp-dotfiles-apply-all` の `references/local-flake-migrate.md` の「段階 3 の雛形へ移すとき」)。
     prepare が「移すものはありません」と出したら (ローカル flake が既に今の雛形で clone の `nix/` を読んでいる)、`prepare --always` で
     作業場所を作る (new/flake.nix は今のファイルと同じ)。その compare では、この PC のホストは両側にあるので「同じ」と出る
4. `<作業場所>/new/flake.nix` で、登録したファイルへ移した値をローカル flake から外す。前の雛形なら `local` を雛形の既定に戻し (例:
   `devTracker.enable = false`・`notion.profile = null`・port の行はコメントに戻す)、今の雛形なら足していた `tmp` を消す (**残すと `tmp` が
   登録したホストより先に選ばれる**)。**既定と同じ値を明示した行 (`gitViaGh.enable = true` など) も外す** (登録したファイルに残っている。
   `pjp-dotfiles-apply-all` の `references/local-flake-migrate.md` の「既定と同じ値をあえて書いた行は消さない」は、移すだけのときの決まり)。手で足したホストも module も
   無ければ、外したあとの `new/flake.nix` は `<作業場所>/template.nix` と同じになる (`diff` で確かめられる)
5. もう一度 compare: 1 になり、違いは外した値の分 (登録簿のホスト) と、この PC のホストが足されることだけ、を確かめる。apply の前に
   `DOTFILES_LOCAL_DIR=<作業場所>/new bash <本体>/nix/scripts/setup.sh --which-host` が `<名前><TAB>private` を出すことも見る
6. 「確認の形 (merge のあと)」で出して承認を取り、`apply --accept-changes`
7. `~/dotfiles/setup --which-host` が `<名前><TAB>private` を出すことを確かめ、`~/dotfiles/setup --update` を流してよいかを聞く
   (`--host` は付けない。この PC で switch する)

## 既に登録した PC (値を直す)

- `inspect` の「この PC のホスト: … (ある)」。ローカル flake がまだ clone の `nix/` を読んでいなければ、手順 6 の 3〜7 を先にする
  (入れ直した PC など、登録済みで値を書き足していない雛形なら、手順 6 の 3 の `setup-local-flake.sh --force`)
- 元にするホストは今のそのホスト (`--base <名前>`)。直したい値を反映した下書きを作り、今のファイルとの差 (`diff -u`) を見せて確認を
  取る (手順 2 と同じ関門)。draft は、元のホストに当たっている clone の shared/ を外して描く (「shared/ (…) を外して描いた」と
  出る)。shared/ の値は下書きに出ないので、今のファイルとの差にも出ない
- `compare --base <名前> --private <worktree>` は直した値の分だけ違う (1)。旧い形からも shared/ を外すので、違いはホストのファイル
  どうしだけ。shared/ は clone と作業ツリーで同じかが 1 行で出る (手順 4 の表の下)。今と同じなら何もしない
- **設定グループを変える** (`group` を書く・変える。`all` から `minimum` へ、など) ときは、新しいグループに入らない道具のうち、今使っているもの
  (Claude Code・Dev Tracker・1Password・ntn・claude-skills・cc-pages・`~/h`・git の名前とメールなど) を 1 つずつ足すか聞く (足さなければ、その PC
  から外れる)。前のグループ (`personal`・`company`・`client`) を書いたファイルは評価が止まるので、本体の `nix/README.md`「前のグループから移す」の
  行で書き直す。
  `compare` は drvPath だけを見るので、何が外れるかは `bash <p> summary --host <名前>` (今の値) と、出し直した
  `docs/hosts/nix/<名前>.md` を比べて見せる (図で見せるなら、HTML 版の「重ねて比べる」のタブ)。足して今と同じものにそろえたなら、`compare` は 0 にはならない (`group.json` が変わる)。`config.dotfiles` の違いが
  `group` だけであることを見る (足し戻した道具の値は今と同じ on なので、違いに出ない)
- どの場合も、手順 3 の「要約を出し直す」を同じ PR に入れる

## 要約だけを出し直す

setup の警告のまとめに「dotfiles-private のこの PC のホストの要約 (`docs/hosts/nix/<名前>.md` と HTML 版) が今の設定と違います」(か「がありません」) が
出たとき・本体のグループの表や既定を変えたとき。ホストのファイルは触らない。

- 警告に「本体 … が upstream より … commit 遅れているので、まだ出し直さない」と出ていたら、出し直さない。その PC の本体が古いだけで、
  要約は新しい本体で出し直してあることが多い。`~/dotfiles/setup --self-update --update` を流してもらい、まだ出るかを見る

1. dotfiles-private の worktree (手順 3 と同じ作り方。main の clone には書かない) で、手順 3 の「要約を出し直す」と同じく、dotfiles の
   origin/main を写した本体で `summaries --private <worktree> --nix-dir <写した本体>/nix` を流す (setup が比べたのは、その PC のローカル
   flake が指す本体。origin/main より古いなら、要約を古い形に戻す PR になるので出さない)
2. `git -C <worktree> diff --stat` で書き換わったファイルを見て、変わり方を 1〜2 行にまとめる (例: 本体に道具の switch が増えた)
3. commit・push・PR (ホストの値は変わらないので compare は要らない。本文に、何で古くなったかと出し直したことを書く)。merge のあと、
   その PC の `~/dotfiles/setup --update` で警告が消える

## 確認の形 (登録)

手順 3 の前に、この順で出す。

1. 何をするか: dotfiles-private に `nix/hosts/<名前>.nix` (初めてなら README も) を足す PR を出す。merge のあとローカル flake を移すまで、
   setup はまだそのホストを選ばない
2. 元にしたホストと、そう決めた理由 (今の世代と一致した・前に決めた値・一致しないので推した、など)
3. 下書きの全文 (と README の追記)
4. compare の結果 (scratchpad の写しで比べた値)。登録で変わる所・変わらない所: 署名 (`onePassword`)・Notion の宛先 (`notion.profile`)・
   Dev Tracker・cc-pages の port・WSL の値。型を元にして足した値は、変わる所として並べる。shared/ が足す値 (compare の
   「shared/ が足す値」) も、登録でこの PC に当たる値として並べる (登録した全 PC に効く値で、ホストのファイルには書かない)。
   2 段目のあとに `--host <型>` で当てると、値は登録したファイルではなく本体の既定から来る (Dev Tracker も off。shared/ の値も
   当たらない。setup は警告するだけ) ことも書く
5. notes (前の雛形の `local` の、dotfiles の外の行) と `# TODO:` の行をどうするか
6. 問い: 「この内容で dotfiles-private に登録してよいですか」(残る判断は、推奨と理由を添えて選択肢ごとに)

## 確認の形 (merge のあと)

`pjp-dotfiles-apply-all` の `references/local-flake-migrate.md` の「確認の形」に、次を足す。

- `--host` なしで当たるホストの中身は変わらない (手順 6-2 の compare が 0)。「同じ (shared/ の値だけ違う)」だったなら、shared/ が足す値の
  分だけ変わる (その値を並べる)。apply が「値が変わるので反映は setup --update」と出すのは登録簿のホストの話で、`setup --update` は lock を
  張り直し、登録したホストへ切り替えるために流す
- ローカル flake から外した値 (前の雛形の `local`・`tmp`) と、外したあとに効く場面 (前の雛形の `local` は、`--host <型>` で当てたときだけ。
  `tmp` は消すので効かない)。`setup-local-flake.sh --force` で作り直すなら、作り直す前と後の差分 (stub → clone の 1 行と、雛形の版の印。
  WSL の PC なら tmp の例 (コメント) の `windowsUserName` の行も変わりうる。作り直すと、setup-local-flake.sh が引いた名前が入る)
- `DOTFILES_LOCAL_DIR=<作業場所>/new` の `--which-host` が `<名前><TAB>private` だったこと

## よくある誤り

| やりがちなこと | どうするか |
| --- | --- |
| 確認の前に dotfiles-private の作業ツリーに書く | 下書きと比べるのは scratchpad。確認の答えのあとで置く |
| dotfiles-private の main の clone で branch を切る・書く | 別の worktree に書く |
| 今の世代と一致するかで「中身が同じ」を決める | compare (同じ本体・同じ lock の旧い形と新しい形) で決める |
| 下書きを手で一から書く | draft が描く (既定と同じ明示の値・WSL の値も) |
| 登録の PR を出して終わる | merge のあとローカル flake を移すまで setup は選ばない。`--which-host` で確かめる |
| 比べている間に本体を pull・編集する | 本体を写して使う |
| ファイル名を好きな名前にする | `private-host.sh name` の名前 (setup がその名前を探す) |
| 一致するホストが無いのに、setup が選ぶホストや型で黙って進める | 前に決めた値と候補を並べてユーザーに確かめる (署名の有無などで値が変わる) |
| 移したあとも local に値を残す (既定と同じ明示の値も) | 登録したファイルが持つので外す。残すと 2 か所に同じ値が並び、片方だけ直してずれる |
| ホストのファイルを足す・直したのに、要約 (`docs/hosts/` のページ) を出し直さない | 同じ PR で `summaries` を流す。出し直さないと、merge のあと各 PC の setup が「要約が今の設定と違います」と出し続ける |
| 要約の md・HTML 版を手で直す | 生成物 (md の末尾に断りがある)。ホストのファイルか本体を直して `summaries` で出し直す (md の「📝 Notion で開く」の行だけは Notion に写す道具が書く) |
| 前の置き場 (`nix/hosts/<名前>.md`・`nix/hosts/README.md`) に要約を出す・残す | 要約は `docs/hosts/` に移した (ADR 093。dotfiles-private の main では消してある)。移す前に切った branch に残っていたら消し、新しい本体で `summaries` を流し直す (`nix/hosts/README.md` は `docs/hosts/` への案内だけの手書きのファイル) |
| 古い本体 (その PC の checkout) で `summaries` を流す | 新しい本体が書いた要約を古い形に戻す。dotfiles の origin/main を写した本体を `--nix-dir` に渡す |
| `minimum` にして、使っていた道具 (Claude Code・Dev Tracker・1Password・ntn など) を足し忘れる | `minimum` では基本の道具のほかは既定で off。今使っているものを 1 つずつ聞いて足し、要約で on/off を確かめる (Dev Tracker を足して claude-skills を足し忘れると、評価で止まる) |
| 登録したのに `tmp` を残す | `tmp` が登録したホストより先に選ばれる (ローカル flake のホストが先)。外す |
| 登録したのに `initial` を残す | `tmp` と同じく、登録したホストより先に選ばれる (setup が外し方を出す)。`setup-local-flake.sh --force` で作り直して外す |
| 前の版の `--initial` が書いた `initial` (グループを書いていない) を元にする | 本体を新しくすると `minimum` に縮んでいて、Claude Code まわりが入っていない。登録の前に `setup-local-flake.sh --force --initial` で今の `initial` に作り直してから元にする |
| 型を元にした下書きをそのまま登録する | 型には PC の値が無い (WSL・署名・Dev Tracker など)。要る値を聞いて足す |
| 段階 3 で消えたホストを、今の本体で draft・compare する | 評価できない (3)。消す前の本体を写して `--nix-dir` に渡す (「前提」) |
| 値を書き足した flake を `setup-local-flake.sh --force` で作り直す | 値と足したホストが消える (退避も無い)。値があれば local-flake-migrate.sh で移す |
| shared/ の値の違いを下書きの誤りと読み、下書きに書き写す | shared/ は登録した全ホストに足す値。compare は外して比べ、別に出す。ホストのファイルに書くと 2 重になる (list はつながって項目が 2 つになる) |
| 登録したホストを元にした compare の shared/ の値を「登録で増える値」と伝える | この PC には clone の shared/ がもう当たっている。増えるのは、clone と作業ツリーの shared/ が違うと出たときの、その違いだけ |
| private の値を dotfiles の PR の本文や文書に書く | private の値は dotfiles-private の中だけ |

## 関連

- dotfiles の `nix/README.md`「dotfiles-private に登録したホスト」「設定グループ」「新規マシンの手順」・`nix/groups.md`・ADR 026・ADR 027・
  ADR 030 (`nix/shared/`)・ADR 031 (登録の compare と draft の shared/ の扱い)・ADR 057 (設定グループとホストの要約)・ADR 109 (グループを道具の集合に)・
  ADR 093 (要約を `docs/hosts/` の図の HTML にする)
- `pjp-dotfiles-apply-all` の `references/local-flake-migrate.md` — 手順 6 の、ローカル flake を今の雛形へ移す側 (skill は明示呼び出し専用なので、ファイルを読む)
- pjp-hc-child — dotfiles-private の worktree を作る・子に任せる
- pjp-dev-tracker — PR とチケットを結ぶ
- pjp-machine-add-remove (claude-skills) — machine を足す・外す・作り直すときに一緒に直すものの表 (この skill はその 1 行)
- dotfiles の `nix/README.md`「claude の token の置き場を宣言する」・dotfiles-private の ADR 112 (Notion の API キー)・ADR 123 (claude の token)
