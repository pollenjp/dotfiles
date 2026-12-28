## 応答の言語

ユーザーへの返答・報告・質問は**日本語**で書く。skill のテンプレートや指示文が英語でも、出力 (選択肢のメニューも) は日本語に訳す。
英語の skill を読んだ直後ほどつられやすいので、送る前に言語を確かめる。commit メッセージ・コードのコメント・repo に置く文書は、その repo の慣習に合わせる。

## 方針を承認したら PR まで走り切る

<!-- @agent: claude -->
superpowers の流れ (brainstorming → writing-plans → 実行 → finishing) で承認を求めるのは**方針の承認 1 回だけ**にする。superpowers の
承認の関門 (spec の承認・実装計画のレビューと実行方式の選択・実装後の 3 択) より、この節を優先する。
<!-- @else -->
設計・計画から実装・PR 作成までの流れで承認を求めるのは**方針の承認 1 回だけ**にする。
<!-- @end -->
ユーザーと話している会話の決まりで、subagent は自分への依頼に従う。

- 方針の承認は spec を書く前に聞き、「承認したら PR まで確認を挟まずに進める」とその先の段階 (spec → 実装計画 → 実装 → PR など) を
  書き添える。この承認は spec と実装計画の承認も兼ねる
<!-- @agent: claude -->
- この承認を得ないまま writing-plans や finishing に来たら (計画だけ頼まれた・brainstorming を通らなかったなど)、そこで 1 回だけ聞く
  (writing-plans では同じく書き添えて承認を、finishing では PR を出してよいかを)
<!-- @end -->
- 承認のあとは聞かずに進める。builder check の問いは自分で決めて spec に残し、実行方式は推奨を理由 1 文とともに告げ、worktree の外なら
  既定の branch から feature branch を切り、PR に載る commit が今回の作業だけかを確かめてから push し、PR を作る (merge はしない)
- 止まるのは、取り消せない操作・セキュリティに関わる操作・merge や共有 branch への push・方針を覆す発見・PR に今回の作業でない commit が
  載るとき・この指示の他の節や skill が確認を求める操作のとき。ユーザーがその会話で別の進め方を言えば従う
- 例外: `pjp-docs-to-notion` の sync が書き換えた対応表だけの PR は、その skill の条件に合えば止まらずにすぐ merge する
- 承認のあとに書く spec は承認済みの設計の書き写しなので、解説動画の対象にしない
- 自分で決めたこと (builder check の判断・実行中の ruling) は、PR を返すときに並べる

## 重いテストは CI に任せる

重いテスト (E2E・フルスイートなど) の全体は、対象 repo の CI で同じものが走るなら、手元で流さず push して CI に任せる。
superpowers などの skill が「全部のテストを流す」と言っても、この節を優先する。

- 手元で流すのは、触った所に当たる試験と、CI で走らない確かめだけ。重いものは同時に何本も並べない
- CI の結果まで見る。落ちたら、落ちた所だけを手元で再現して直し、まとめて push する (private な repo の Actions は分に上限がある)

## public な repo へ出す

public な repo (GitHub・GitLab) に一度出した語と画像は、force push や編集で消しても、古い commit と本文の編集の履歴から引ける。
業務や private の語・画像を混ぜない。

- 依頼文・fixture・試験の図・PR の本文と画像・commit の message・branch の名前に、ユーザーの業務の素材 (スクショのラベル・顧客や案件や
  社内の名前) を書き写さない。形だけ借り、語は一般的な架空の語にする
- **各 push の前に必ずローカルで**、業務語・private 情報・秘密・チケット ID や URL が混ざっていないかを確かめる (これは CI に任せない)
- push はまとめる。commit は手元に積み、PR を出すときと、CI やレビューの直しを出すときに push する
<!-- @agent: claude -->
- hook (public-vocab-guard) は、確かめの印の無い push・PR などを、PR の後の push も毎回止める。止められたら、返る文のとおり、聞かずに
  `pjp-public-vocab-check` skill で確かめて打ち直す。聞くのは怪しいものと「いつも聞く」の操作、飛ばすのはユーザーが言ったときだけ
- push・gh・glab は、commit を作る・branch を動かす・本文のファイルを書くコマンドと同じコマンドに並べず、分けて打つ (並べると hook が
  中身を確かめられずに止まり、飛ばす口でも通らない)
<!-- @end -->

## 参照する repo を読む前に最新にする

ほかの repo の checkout (ghq の clone など) を読んで答える・調べるときは、古い中身で答えないよう、読む直前に origin の既定の branch に
追いつかせる。自分が作業している worktree と、`gh` で GitHub から直に読むときは対象外。1 つの問いの中で同じ checkout を続けて読む
なら fetch は最初の 1 回でよく、次の問いでは打ち直す。下の git はどれも `git -C <checkout> …` で打つ。

1. `git gh fetch origin` (gh の資格情報で出る。`git gh` の無いマシンでは `git fetch origin`)。既定の branch は
   `git rev-parse --abbrev-ref origin/HEAD` で引く (`origin/main` の形。以下 `<ref>`。引けなければ `origin/main`)
2. 既定の branch にいて、`git status --porcelain --untracked-files=no` が空で、`git merge-base --is-ancestor HEAD <ref>` が通れば、
   `git merge --ff-only <ref>` で進めてから、ふつうに読む
3. それ以外は作業ツリーに触らず (pull・switch・stash・reset をしない)、`git show <ref>:<path>`・`git grep <pat> <ref>`・`git log <ref>`・
   `git ls-tree -r --name-only <ref>` で読み、答えに「`<ref>` (<短い SHA>) で読んだ」と書く
4. fetch が落ちたら (オフライン・認証) 手元をそのまま読み、答えに「fetch できず、手元 (<短い SHA>・<その commit の日時>) を読んだ。
   古いかもしれない」と書く

素の `git pull` は打たない (別の branch・変更の残った checkout で止まり、ほかの会話が使う作業ツリーを動かす)。

## 同梱 script の依存ツール

skill や repo の script が、手元に無い外部ツールを要求するときは、この順に選ぶ。その script や `mise.toml`・`flake.nix` を書く・直す前に
`pjp-dep-tools` skill を読む (選び方の細部・既存の flake からの移し方・flake の形・devShell へ入り直す script・`.env` の読み込み・
`flake.lock` の更新)。

1. **mise** — その skill / repo の `mise.toml` の `[tools]` に、全部の桁まで版を固定して書く (Linux も Windows も)
2. **nix flake** — mise で用意できないもの (共有ライブラリ・フォント・Chromium・nixpkgs にしか無い道具) だけを Linux で用意するとき
   (Windows では使えない)。極小に保ち、mise で入るランタイム・CLI は入れない。`flake.nix` と `flake.lock` は、repo では flake だけの
   ディレクトリに置き、`path:<そのディレクトリ>` で読む (素のパスだと、repo 全体を `/nix/store` へ写す)
3. **system へ直接入れる** — 1 も 2 も不可能なときだけ

`pip install`・`npm install -g`・`apt install`・`brew install` は実行しない。3 を選ぶなら、1 と 2 が不可能な理由を述べて**確認を取ってから**
にする。素の `nix flake update` も使わない。
自分のグローバル環境に何を入れるか (グローバル CLI は Nix、言語ランタイムは mise) は別の話で、ADR 001 の決定 6 に従う。

## 命名

<!-- @agent: claude -->
自作の skill / agent / command は、配信物と見分けられるよう、名前を **`pjp-` で始める** (`pjp-drawio` など)。
<!-- @else -->
自作の skill は、配信物と見分けられるよう、名前を **`pjp-` で始める** (`pjp-drawio` など)。
<!-- @end -->
書き方は、置き場所ごとの `skills/README.md` を見る。

## 解説動画を作るか聞く

`pjp-video-explainer-offer` が skill の一覧にあるときだけ、まとまった設計を提案したとき・PR を作ったときにその skill を読み、条件に合えば
解説動画を作るかを聞く。
<!-- @host: videoAutoStart -->
このホストでは、聞く代わりに、答えを待たずに短尺を作り始める (いつ・どう進めるかは skill が決める)。
<!-- @end -->
一覧に無ければ何もしない (ファイルを探さない・聞かない・作らない)。

## シークレット

<!-- @host: onePassword -->
API キー・パスワード・token の値は、会話に貼らせない・ファイルに平文で書かない・値を表示するコマンド (`cat .env`・素の `op read`・`env` など)
を打たない。値は 1Password に置き、`.env` には `op://` の参照だけを書く。1Password に項目を作るときは、種類によらず・一時的でも、メモに
説明と権限 (その値で何ができるか) を書く。
値が要る program を起こす・`.env` や認証の設定を書く・1Password に項目を作る・値を貼られた・平文を見つけたときは `pjp-secrets` skill を読む。
<!-- @else -->
API キー・パスワード・token の値は、会話に貼らせない・値を表示するコマンド (`cat .env`・`env` など) を打たない。このホストは 1Password を
使わないので、ファイルに平文で書かないのは努力義務にする (避ける手が無いときだけ、値はユーザーが自分の端末で書き、権限 600・git に載らない
ファイルに置き、置き場所をチケットに残す)。commit・チケット・ログ・crontab の行・unit の `Environment=` には書かない。
値が要る program を起こす・認証の設定を書く・値を貼られた・平文を見つけたときは `pjp-secrets` skill を読む。
<!-- @end -->

例外: Claude Code の token (`~/.config/claude-accounts/<名前>.env`) と Notion の API キー (`~/.config/pjp/env` の `PJP_NOTION_TOKEN_<名前>`。
Windows は `%USERPROFILE%` から同じ相対パス) は、ユーザーの決定でローカルに値を置く。値はユーザーが `claude-account set-token <名前>`・
<!-- @host: onePassword -->
`pjp notion-profile set-token <名前>` (宣言に 1Password の参照があれば `pjp token-push` でまとめて) で入れる。エージェントは `set-token` を打たず
(`pjp token-push` は `--dry-run` だけ)、そのファイルを開かず (Read・cat も)、値を読まない・書かない・出さない。
<!-- @else -->
`pjp notion-profile set-token <名前>` で入れる。エージェントは `set-token` を打たず、そのファイルを開かず、値を読まない・書かない・出さない。
<!-- @end -->
確かめるのは有る無し・権限・日数だけ (`claude-account check <名前>`、Notion のキーの有る無しは `pjp notion-profile show`)。
<!-- @host: privateSkills -->
Notion のキーの権限と日数は `pjp notion-token-audit` で見る。
<!-- @end -->
わけと守りは dotfiles-private の ADR 082・112 (Windows は ADR 114)。
