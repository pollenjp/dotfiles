---
name: pjp-dotfiles-register-host
description: >-
  この PC (Linux / macOS / WSL) の home-manager のホストを dotfiles-private の nix/hosts/<user>@<hostname>.nix に登録するとき・登録した値を
  直すとき (設定グループ (group) を変える・道具の switch を足す・外すときも) に使う。「この PC を dotfiles-private に登録して」「--host を
  付け忘れる」「PC ごとに ~/dotfiles/flake.nix を切り替えるのが面倒」「ホストの値を private に置きたい」「この PC に Claude Code (や
  herdr-core・ntn など) を足して」「この PC のグループを minimum (か all) にして」と言われたとき、setup が「dotfiles-private に、この PC の
  ホスト … があります」「この PC は dotfiles-private に … として登録されていますが」「ホストの要約 … が今の設定と違います / がありません」と
  知らせたとき、ホストの要約 (dotfiles-private の docs/hosts/。Windows のホストの分も) を出し直すとき、登録の PR が merge されて
  ~/dotfiles/flake.nix を仕上げるとき、新しい PC を登録するときに読む。machine (PC・VM・WSL) を足す・外す・作り直すときは
  pjp-machine-add-remove と一緒に読む。ローカル flake を今の雛形へ移すだけの話は skill pjp-dotfiles-apply-all の
  references/local-flake-migrate.md、Windows のホストの値 (win/hosts/*.toml) を手元の host.toml から移す・直すのは
  pjp-dotfiles-register-win-host の側。
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-register-host

その PC のホストの定義と値の全部を、private な dotfiles-private の `nix/hosts/<user>@<短い hostname>.nix` に 1 PC 1 ファイルで置く。
ローカル flake (`~/dotfiles/flake.nix`) の雛形がその clone の `nix/` を読み、setup は `--host` なしでそのホストを選ぶ。ローカル flake の値は
そのホストに当たらない (ファイルが値の全部を持つ)。

dotfiles-private の `nix/shared/*.nix` は、登録した全ホストに足す module (ホストのファイルの外の値)。登録するとこの PC にも当たるが、
**ホストのファイルには書かない** (2 重になる。list はつながって項目が 2 つになる)。draft と compare は shared/ を外して扱い、足す値は別に出す。

決まった処理 (調べる・下書き・比べる・要約) は本体の `nix/scripts/private-host.sh` が持つ (引数は `--help`)。ここは手順・判断・確認の取り方。

## 場面と読む所

「書く前に必ず確認を取る」「どの会話が何をするか」「前提」は、どの場面でも読む。かっこの中は、そのファイルへ移した節の名前。

| 場面 | 読む所 |
| --- | --- |
| まだ登録していない PC (新しい PC も) を登録する | `references/register.md` (はじめにユーザーへ伝える・1. 調べる・2. 下書きを描いて確かめる・型を元にする登録・initial を元にする登録・確認の形 (登録)) → 下の手順 3〜5 → merge のあと `references/after-merge.md` |
| 登録の PR が merge された・setup が「この PC のホスト … があります」と知らせた・登録したのに `tmp` や `initial` が残っている | `references/after-merge.md` (6. merge のあと・確認の形 (merge のあと)) |
| setup が「… として登録されていますが、… を当てます」と知らせた | 登録したホストで当てるなら、知らせのとおり `--host` などを外して流す。ローカル flake が dotfiles-private の `nix/` を読んでいないとも出ていれば `references/after-merge.md` |
| 登録した値を直す (グループ・道具の switch も) | 下の「既に登録した PC (値を直す)」 |
| setup が「ホストの要約 … が今の設定と違います / がありません」と知らせた・Windows のホストの PR で CI が要約を足さない | 下の「要約だけを出し直す」 |
| machine (PC・VM・WSL・hc の machine) を足す・外す・作り直す | 下の「machine を足す・外す・作り直すとき」 |
| draft・compare が 3 で落ち、元のホストが `pollenjp@wsl`・`pollenjp@wsl-no-1password`・`pollenjp@laptop` | `references/removed-base.md` (元にするホストが段階 3 で公開の登録簿から消えた PC) |
| Windows のホストの値 (`win/hosts/*.toml`) を移す・直す | skill `pjp-dotfiles-register-win-host`。この skill の手順は使わない (受け持つのは要約の出し直しだけ) |

## 書く前に必ず確認を取る

関門は 2 つ。どちらも「登録して」「さっとやって」と頼まれていても同じ (頼まれたのは登録で、何が変わるかはまだ見せていない)。

| 関門 | 見せるもの |
| --- | --- |
| dotfiles-private の作業ツリーに書く前 | `references/register.md` の「確認の形 (登録)」。値を直すときも同じ形で、差は今のファイルとの `diff -u` |
| `~/dotfiles/flake.nix` を書き換える前 | `references/after-merge.md` の「確認の形 (merge のあと)」 |

下書きは scratchpad に描き、比べるのも scratchpad の写しで先にできる。dotfiles-private の作業ツリーには、確認の答えが来てから置く。

## どの会話が何をするか

| 手順 | する会話 |
| --- | --- |
| 1 調べる・2 下書きと確認・6 merge のあとのローカル flake | その PC の会話 (今の世代とローカル flake はその PC にしか無い) |
| 3 書く・4 比べる・5 PR | dotfiles-private の worktree の会話。今の会話が集約ハブ (`~/h`) や別の repo なら、pjp-hc-child の手順で dotfiles-private の子に、確かめた下書きと元にしたホストを渡して任せる |

## 前提

- `<p>` は本体の `nix/scripts/private-host.sh` のフルパス。`bash <p> <コマンド>` で流す (Bash tool はシェルの変数を次の呼び出しへ持ち越さない)。
  draft と compare が評価する本体は、ローカル flake が別の本体を指していても、この script の repo の `nix/`
- **比べる間、本体の checkout を動かさない** (pull・編集・別の作業の commit。途中で変わると比べ方がずれる)。動きうるなら、`git -C <本体> status` で
  commit していない変更が無いことを見てから `mkdir -p <scratchpad>/body && git -C <本体> archive HEAD nix | tar -x -C <scratchpad>/body` で写し、
  その `<scratchpad>/body/nix/scripts/private-host.sh` を `<p>` にする (draft・compare とも)。写しが効くのは private-host.sh だけ
  (local-flake-migrate.sh は git の履歴とローカル flake の本体を使う)
- 作業場所・下書きは scratchpad に作る。`~/dotfiles` と dotfiles-private の main の clone (setup が取る場所) には書かない
- 秘密 (API キー・トークン) を書かない (`~/.config/pjp/env` のもの)。dotfiles-private の `nix/` は誰でも読める `/nix/store` に入る
- private の値 (hostname・Windows のユーザー名・option の値) を public の repo (dotfiles の文書・テスト・skill・PR の本文) に書かない
- PR を出すなら、その会話のチケットに結ぶ (pjp-dev-tracker。dotfiles-private の repo の行)

## 手順

1 (調べる) と 2 (下書きを描いて確かめる) は `references/register.md`。確認の答えが来るまで 3 へ進まない。6 (merge のあと) は
`references/after-merge.md` で、ここまでやらないと setup は登録したホストを選ばない。

### 3. dotfiles-private に書く (dotfiles-private の worktree)

- setup が取る clone の main では branch を切らない・書かない (変更や upstream の無い branch があると、setup が取得を飛ばす)。pjp-hc-child の子の
  worktree か、子を立てない会話なら `git -C <clone> worktree add <場所> -b <branch> origin/main`
- 確かめた下書きを `nix/hosts/<名前>.nix` に置く (頭のコメントは残す。merge のあと、元にしたホストをそこから引く)
- 下の「要約を出し直す」をする
- 全ホストの一枚絵 (`docs/architecture/hosts/`) も作り直す: ホストのファイルを commit してから (HEAD の commit から読む)、worktree の root で
  `go tool hostmap --private-ref HEAD` (本体の option を足した直後で、本体の origin/main にまだ無ければ `--dotfiles <本体の checkout>
  --dotfiles-ref <その branch>`)

#### 要約を出し直す

`docs/hosts/` は全部が生成物 (全ホストの md と図の HTML 版と入口。Windows のホストの分も)。**ホストのファイルを足す・直す PR には、出し直した要約を
必ず入れる** (出し直さないと、各 PC の setup が警告し続ける)。手で直さない。`docs/hosts/` を消して作り直さない (md の 3 行目の
「📝 [Notion で開く](…)」の行は docs を Notion に写す道具が書いたもので、`summaries` は今あるファイルから引き継ぐ。要らなくなったページは
`summaries` が消す)。

- 本体は dotfiles の **origin/main** を写して使う。その PC の checkout で流さない (origin/main より古いと、ほかのホストの新しい要約まで古い形に
  戻す)。本体の option を足す PR と一緒に出すときだけ、その PR の branch の本体を使う

  ```sh
  git -C <本体> fetch origin && mkdir -p <scratchpad>/body-main && git -C <本体> archive origin/main nix | tar -x -C <scratchpad>/body-main
  bash <scratchpad>/body-main/nix/scripts/private-host.sh summaries --private <worktree> --nix-dir <scratchpad>/body-main/nix   # --check は書かずに違いだけ
  ```

- `git -C <worktree> diff` で見て、このホストの `docs/hosts/nix/<名前>.md` (グループ・ホストのファイルで決めた値・効かない道具) が下書きの意図と
  合うかを確かめる (図は `docs/hosts/nix/html/<名前>.html` をブラウザで開く)。ほかのホストのページも変わっていたら、本体の変更で古くなっていた分
  (この PR に入れてよい。PR の本文にそう書く)
- PR の CI (`host-summaries`) も、要約が古ければ branch に commit を足す。Nix の無い Windows の AI の PR と出し忘れのためのもので、Nix のある会話は
  自分で出し直す。Notion への写しは CI ではせず、merge の後に docs-notion の sync を流す

### 4. 比べる (dotfiles-private の worktree)

`bash <p> compare --base <元のホスト> --private <worktree>` (ローカル flake はその PC の `~/dotfiles`。写しなら `--flake <写し>`)

| 終了コード | 意味 | すること |
| --- | --- | --- |
| 0 (drvPath が同じ) | この登録で世代の中身は変わらない | 次へ |
| 0 (「同じ (shared/ の値だけ違う)」) | ホストのファイルは元のホストの値を全部写せている | 次へ。元のホストが型・`tmp` なら、出力の「shared/ が足す値」は登録でこの PC に増える値なので、確認と PR の本文に書く。下書きには足さない |
| 1 | 違う | 出力の `config.dotfiles の違い` を読む (shared/ の値は別に出る)。下書きの誤りなら直して比べ直す。ユーザーが値を変えると決めた違い (型を元にして値を足した、など) なら、PR の本文にそう書く |
| 2 | 使い方の誤り・登録のファイルが無い | 出力のとおり直す |
| 3 | 旧い形が評価できない | ローカル flake の値が今の本体と合わない (option の削除など)。`pjp-dotfiles-apply-all` の `references/local-flake-migrate.md` の「旧い flake が評価できないとき」。「shared/ (…) を外して評価した」と出ていれば、元の登録したホストのファイルが shared/ に頼っている (shared/ の module が宣言した option を使う、など) |
| 4 | 登録したホスト (shared/ を足した形) が評価できない | ファイルの誤り (構文・option の名前)、または list でない option を shared/ とホストのファイルの両方に書いた (片方を `lib.mkDefault` にするか、ホストのファイルから外す)。直して比べ直す |

- 「中身が同じ」を今の世代との一致で決めない (本体を進めると、skill を 1 つ足しただけでも世代が変わる)。出力の「参考: 今の世代 …」は参考
- 「shared/ を外した新しい形を評価できない」と出たら、ホストのファイルが shared/ に頼っている。違いに shared/ の値も混ざるので、冒頭の
  「shared/ の module: …」の行のファイルが足す値を除いて読む
- 元のホストが登録したホスト (値を直す・merge のあとの比べ直し) なら、shared/ はこの PC にもう当たっている。「登録で増える値」と伝えない。
  「clone と作業ツリーの shared/ が違う」と出たときだけ、その違いの分も merge のあとに変わりうるので、PR の本文に「この PR の差ではない」と
  添えて書く

### 5. commit・push・PR (dotfiles-private の worktree)

`nix/hosts/<名前>.nix`・出し直した要約 (`docs/hosts/`)・一枚絵を commit して PR を出す。merge はユーザー。PR の本文に書くもの:

- 元にしたホストと compare の結果 (drvPath が同じ。「同じ (shared/ の値だけ違う)」なら、そう書いて shared/ が足す値を並べる)
- グループや道具の switch を変えた (group を書いた・道具の行を足した、など) なら、要約の何が変わったか

## 既に登録した PC (値を直す)

1. `bash <p> inspect` が「この PC のホスト: … (ある)」と出すことを見る。ローカル flake がまだ clone の `nix/` を読んでいなければ、
   `references/after-merge.md` の 3〜7 を先にする
2. 今のファイルを scratchpad に写し (`git -C <clone> fetch origin` の後に `git -C <clone> show 'origin/main:nix/hosts/<名前>.nix'`)、直したい行だけを
   変える (draft で描き直さない。手書きのコメント・印・`minVersion` の書き方が消える)。確認の前に比べ (写しの作り方は `references/register.md` の
   手順 2 の 4。clone の `nix/shared/` も写す)、今のファイルとの差 (`diff -u`) と一緒に見せて確認を取る (上の関門)。shared/ の値は書かない。
   道具の行の書き方と、一緒に要る行は `references/register.md` の「型を元にする登録」の表と、その下の箇条
3. 手順 3 (要約と一枚絵も同じ PR に入れる) → 手順 4 の `compare --base <名前> --private <worktree>` → 手順 5。compare は直した値の分だけ違う (1)。
   今と同じなら何もしない
4. merge のあと、その PC で `~/dotfiles/setup --steps private-fetch` を流し、`~/dotfiles/setup --update` を流してよいかを聞く (流すまで、直した
   値はその PC に入らない)

**設定グループを変える** (`group` を書く・`all` から `minimum` へ、など) とき:

- 新しいグループに入らない道具のうち、今使っているもの (Claude Code・Dev Tracker・1Password・ntn・claude-skills・cc-pages・`~/h`・git の名前と
  メールなど) を 1 つずつ足すか聞く (足さなければ、その PC から外れる)
- 何が外れるかは compare には出ない (drvPath だけを見る)。`bash <p> summary --host <名前>` (今の値) と、出し直した `docs/hosts/nix/<名前>.md` を
  比べて見せる (図で見せるなら、HTML 版の「重ねて比べる」のタブ)
- 足して今と同じ道具にそろえても compare は 0 にならない (`group.json` が変わる)。`config.dotfiles` の違いが `group` だけであることを見る
- 前のグループ (`personal`・`company`・`client`) を書いたファイルは評価が止まる。出る案内のとおり、本体の `nix/README.md`「前のグループから移す」の
  行で書き直す

## 要約だけを出し直す

setup の警告「dotfiles-private のこの PC のホストの要約 … が今の設定と違います」(か「がありません」) が出たとき・本体のグループの表や既定を変えた
とき・Windows のホストの PR で CI が要約を足さなかったとき。ホストのファイルは触らない。

1. 警告に「本体 … が upstream より … commit 遅れているので、まだ出し直さない」とあれば、出し直さない (要約は新しい本体で出し直してあることが
   多い)。`~/dotfiles/setup --self-update --update` を流してもらい、まだ出るかを見る
2. dotfiles-private の worktree (手順 3 と同じ作り方。main の clone には書かない。まだ merge していない Windows のホストの PR の分なら、その PR の
   branch から切る) で、「要約を出し直す」をする
3. `git -C <worktree> diff --stat` で書き換わったファイルを見て、変わり方を 1〜2 行にまとめる (例: 本体に道具の switch が増えた)
4. commit・push・PR (ホストの値は変わらないので compare は要らない。本文に、何で古くなったかと出し直したことを書く)。merge のあと、その PC の
   `~/dotfiles/setup --update` で警告が消える

## machine を足す・外す・作り直すとき

ホストのファイルは、一緒に直すもの (ssh の接続先・hc の machine・定期の一覧・台帳など) の 1 つにすぎない。skill `pjp-machine-add-remove`
(claude-skills) を読み、その表を上から順になぞる (この skill は「dotfiles-private のホスト」の行を受け持つ)。その skill が一覧に無いマシンでは、
下の 3 つと dotfiles の `nix/README.md`「新規マシンの手順」に従う。

- 足す: ホストのファイルに、その machine に置く token の宣言も書く (Notion の API キーの `notion.tokens`、claude の setup-token の token の
  `claude.tokens`。素の claude を token で起こすなら `default`、既定のアカウントなら `personal`・`work`。書き方は本体の `nix/README.md`
  「Notion の API キーの種類を宣言する」「claude の token の置き場を宣言する」)。同じ token を置くほかのホストと同じ
  呼び名・参照にする
- 外す: ホストのファイルを消す PR で、その machine の token の宣言も消える。同じ token (同じ呼び名・参照) をほかのホストにも置いているなら、
  回す (作り直す) かをユーザーに聞く (外した machine に token が残っているかもしれない)
- 作り直す: 新しい machine では set-token を打ち直す (token のファイルと入れた時刻の控えは machine の中にある)。控えの時刻は貼り直した時に
  なり、token を出した時ではない。出してから日が経った token なら、同じ呼び名のほかのホストの行・1Password の項目の日付で数え、期限が
  近ければ貼り直さずに回す (dotfiles の `nix/README.md`「棚卸し (claude-account audit)」)
