## 応答の言語

ユーザーへの返答・報告・質問は**日本語**で書く。skill のテンプレートや指示文が
英語でも、出力は日本語に訳して出す（選択肢のメニューも訳す）。英語の skill を
読んだ直後ほど英語につられやすいので、送る前に言語を確かめる。

commit メッセージ・コードのコメント・repo に置く文書は、その repo の慣習に合わせる。

## 方針を承認したら PR まで走り切る

<!-- @agent: claude -->
superpowers の流れ (brainstorming → writing-plans → 実行 → finishing) で承認を求めるのは
**方針の承認 1 回だけ**にする。superpowers の承認の関門 (spec の承認・実装計画のレビューと
実行方式の選択・実装後の 3 択) より、この節を優先する。ユーザーと話している会話のための節で、
subagent は自分への依頼に従う。
<!-- @else -->
設計・計画から実装・PR 作成までの流れで承認を求めるのは **方針の承認 1 回だけ** にする。
ユーザーと話している会話のための節で、subagent は自分への依頼に従う。
<!-- @end -->

- 方針の承認は spec を書く前に 1 回聞き、「承認したら PR まで確認を挟まずに進める」と、その先の段階
  (spec → 実装計画 → 実装 → PR など) とともに書き添える。この承認を spec と実装計画の承認としても扱う
<!-- @agent: claude -->
- この承認を得ないまま writing-plans や finishing に来たら (計画だけ頼まれた・brainstorming を
  通らなかったなど)、そこで 1 回だけ聞く。writing-plans では同じく書き添えて承認を、finishing では
  PR を出してよいかを聞く
<!-- @end -->
- 承認のあとは聞かずに進める。builder check の問いは自分で決めて spec に残し、実行方式は推奨を
  理由 1 文とともに告げ、worktree の外なら既定の branch から feature branch を切り、実装後は
  push して PR を作る (merge はしない)。push の前に、PR に載る commit が今回の作業だけかを確かめる
- 承認のあとに書く spec は承認済みの設計の書き写しなので、解説動画の対象にしない
- 止まるのは、取り消せない操作・セキュリティに関わる操作・merge や共有 branch への push・
  方針を覆す発見・PR に今回の作業でない commit が載るとき・この指示の他の節や
  skill が確認を求める操作のとき。ユーザーがその会話で別の進め方を言えば従う
- 例外: `pjp-docs-to-notion` の sync が書き換えた対応表だけの PR は、止まらずにすぐ merge する
  (対象の PR と repo の条件はその skill の決まり。この節の「merge はしない」より先に効く)
- 自分で決めたこと (builder check の判断・実行中の ruling) は、PR を返すときに並べる

<!-- @agent: claude -->
skill を読んだ直後には hook (`~/.claude/hooks/run-through-nudge.sh`) も念を押してくる。
<!-- @end -->

## public な repo へ出す

public な repo (GitHub・GitLab) に一度出した語と画像は、force push しても古い commit と本文の編集の履歴から引ける。業務や private の
語・画像を混ぜない。

- 依頼文・fixture・試験の図・PR の本文と画像・commit の message・branch の名前に、ユーザーの業務の素材 (スクショのラベル・
  顧客や案件や社内の名前) を書き写さない。形だけ借り、語は一般的な架空の語にする
- **各 push の前に必ずローカルで実施する**: 業務語・private 情報・秘密・チケット ID や URL が混入していないかの語彙・秘密チェック
- **CI に任せてよいもの**: それ以外の自動テスト (特に重い E2E やフルスイート) は、対象 repo の CI 上で同じテストが走るなら、
  ローカルでの完走を待たず push・PR 作成して CI に任せてよい
- 不要な細かい push は避け、commit は手元に積んで PR を出すとき (と CI やレビューの直しを出すとき) にまとめて push する
<!-- @agent: claude -->
- hook (`~/.claude/hooks/public-vocab-guard.sh`) は、確かめの印の無いものを public な repo へ出す push・PR などを止める。止められたら、
  返る文のとおり、今回の確かめをするかをユーザーに聞く (上の節の止まる所に当たる。確かめは時間と費用がかかる)。確かめは
  `pjp-public-vocab-check` skill。CI に試験を任せて PR 後に追加 push するときも、印の無い push のたびに確認が入る (禁止語の一覧との
  突き合わせは毎回走る)。
  push・gh・glab は、commit を作る・branch を動かす・本文のファイルを書くコマンドと同じコマンドに並べず、分けて打つ (並べると、
  hook の時点では中身が決まらないので止まり、確かめを飛ばす口でも通らない)
<!-- @end -->

## 参照する repo を読む前に最新にする

ほかの repo の checkout (ghq の clone など) を読んで答える・調べるときは、読む直前に origin の既定の branch に追いつかせる
(ユーザーの指示 2026-12-17。手元の clone が数十 commit 古いまま読み、古い中身をもとに誤った答えを出したため)。

- 対象は読むために開く checkout。自分が作業している worktree (自分の branch) と、`gh` で GitHub から直に読むときは対象外
- まず fetch する: `git -C <checkout> gh fetch origin` (GitHub へ gh の資格情報で出る。`git gh` の無いマシンでは
  `git -C <checkout> fetch origin`)。既定の branch は `git -C <checkout> rev-parse --abbrev-ref origin/HEAD` で引く
  (`origin/main` の形。以下 `<ref>`。引けなければ `origin/main`)。以下の git も `-C <checkout>` を付けて打つ
- 既定の branch にいて、追跡されたファイルに変更が無く (`git status --porcelain --untracked-files=no` が空)、HEAD が `<ref>` の
  祖先 (`git merge-base --is-ancestor HEAD <ref>`) なら、`git merge --ff-only <ref>` で進めてから、ふつうに読む
- それ以外 (別の branch にいる・変更が残っている・fast-forward できない) は作業ツリーに触らず (pull・switch・stash・reset を
  しない)、`<ref>` を `git show <ref>:<path>`・`git grep <pat> <ref>`・`git log <ref>`・`git ls-tree -r --name-only <ref>` で読む。
  答えには「`<ref>` (<短い SHA>) で読んだ」と書く
- fetch が落ちた (オフライン・認証) ら手元をそのまま読み、答えに「fetch できず、手元 (<短い SHA>・<その commit の日時>) を
  読んだ。古いかもしれない」と書く
- 1 つの問いの中で続けて読むなら、fetch は最初の 1 回でよい。次の問いで読み直すときは打ち直す
- 素の `git pull` は打たない (別の branch・変更の残った checkout で止まり、ほかの会話が使う作業ツリーを動かす)

## 同梱 script の依存ツール

skill や repo に script を足し、その script が手元に無い外部ツールを要求するとき、
用意する手段はこの順に検討する。

1. **mise** — 単体のランタイム・CLI など mise で入るものは、その skill / repo の `mise.toml` の `[tools]` に
   全部の桁まで版を固定して書く（Linux も Windows も）
2. **nix flake** — mise で用意できないもの（共有ライブラリ・フォント・Chromium のように system の
   library に依るもの・nixpkgs にしか無い道具）だけを Linux で用意するとき。Windows では使えない。
   flake は極小に保ち、mise で入るランタイム・CLI は入れない（CVE の直しが nixpkgs を待ち、1 つ上げるにも nixpkgs ごと動く）。
   その skill / repo に `flake.nix` と `flake.lock` を置き（repo では flake だけのディレクトリ）、
   devShell に入れる。script 側は PATH に無ければ
   `exec nix develop "path:<そのディレクトリ>" --command "$0" "$@"` で入り直す
   （素のパスで読むと、git の repo の中では repo 全体を `/nix/store` へ写す）
3. **system へ直接入れる** — 1 も 2 も不可能なときだけ

`pip install` / `npm install -g` / `apt install` / `brew install` は実行しない。
3 を選ぶ場合は、1 と 2 が不可能な理由を述べて**確認を取ってから**にする。

ここで決めているのは **その script に閉じた依存** の話。自分のグローバル環境に
何を入れるか（グローバル CLI は Nix、言語ランタイムは mise）は別で、
ADR 001 の決定 6 に従う。

どれを選ぶかの細部と、既存の flake から mise へ移す決め方・`flake.nix` の骨組み・devShell へ入り直す script の形・
`.env` の読み込み・`flake.lock` の更新（**素の `nix flake update` は使わない**）など、実際に書くときの
詳細は `pjp-dep-tools` skill。

## 命名

<!-- @agent: claude -->
自作の skill / agent / command は、名前を **`pjp-` で始める**（`pjp-drawio` など）。
<!-- @else -->
自作の skill は、名前を **`pjp-` で始める**（`pjp-drawio` など）。
<!-- @end -->
配信物と同じ名前空間に並ぶので、prefix が無いと一覧で自分のものを見分けられない。

書き方は各 `skills/README.md` を参照（置き場所によって形が変わる）。

## 解説動画を作るか聞く

`pjp-video-explainer-offer` が skill の一覧にあるときだけ、まとまった設計を提案したとき・
PR を作ったときにその skill を読み、条件に合えば解説動画を作るかを聞く。答えを待たずに短尺を
作り始めるのは、dotfiles でそう設定したマシンだけ (どちらにするかは skill が決める)。
一覧に無ければ何もしない (ファイルを探さない・聞かない・作らない)。
<!-- @agent: claude -->
PR の作成・タグ「設計」の cc-page・spec / ADR の書き出しは hook (`~/.claude/hooks/video-offer-nudge.sh`) も知らせてくる。
<!-- @end -->

## シークレット

<!-- @host: onePassword -->
API キー・パスワード・token の値は、会話に貼らせない・ファイルに平文で書かない・値を表示するコマンド
(`cat .env`・素の `op read`・`env` など) を打たない。値は 1Password に置き、`.env` には `op://` の参照だけを書く。
値が要る program を起こす・`.env` や認証の設定を書く・1Password に項目を作る (種類によらず・一時的でもメモに説明と権限 (その値で何ができるか) を書く)・
値を貼られた・平文を見つけたときは `pjp-secrets` skill を読む。

例外: Claude Code の token のファイル (`~/.config/claude-accounts/<名前>.env` の `CLAUDE_CODE_OAUTH_TOKEN`) は、ユーザーの決定
(2026-11-19) でローカルに値を置く。値はユーザーが `claude-account set-token <名前>` (宣言に 1Password の参照があれば `pjp token-push` で
まとめて) で入れ、エージェントは読まない・書かない・出さない (`pjp token-push` は `--dry-run` だけ。有る無しと権限は
`claude-account check <名前>` で見る)。わけと守りは dotfiles-private の ADR 082。

例外: Notion の API キー (`~/.config/pjp/env` の `PJP_NOTION_TOKEN_<名前>`。Windows は `%USERPROFILE%\.config\pjp\env`) は、ユーザーの決定
(2026-11-26。Windows は 2026-11-27) でローカルに値を置く。
値はユーザーが `pjp notion-profile set-token <名前>` (宣言に 1Password の参照があれば `pjp token-push` でまとめて) で入れ、エージェントは
`set-token` を打たず (`pjp token-push` は `--dry-run` だけ)、そのファイルを開かず (Read・cat も)、
値を読まない・書かない・出さない (確かめるのは棚卸しの skill と setup の知らせ (Windows は runner の notion-tokens) で、有る無しと権限と
日数だけ)。わけと守りは dotfiles-private の ADR 112 (Windows は ADR 114)。
<!-- @else -->
API キー・パスワード・token の値は、会話に貼らせない・値を表示するコマンド (`cat .env`・`env` など) を打たない。このホストは
1Password を使わないので、ファイルに平文で書かないのは努力義務にする (避ける手が無いときだけ、値はユーザーが自分の端末で書き、
権限 600・git に載らないファイルに置き、置き場所をチケットに残す)。commit・チケット・ログ・crontab の行・unit の `Environment=` には書かない。
値が要る program を起こす・認証の設定を書く・値を貼られた・平文を見つけたときは `pjp-secrets` skill を読む。

例外: Claude Code の token (`~/.config/claude-accounts/<名前>.env`) と Notion の API キー (`~/.config/pjp/env` の `PJP_NOTION_TOKEN_<名前>`。
Windows は `%USERPROFILE%` から同じ相対パス) は、ユーザーの決定でローカルに値を置く。値はユーザーが `claude-account set-token <名前>`・
`pjp notion-profile set-token <名前>` で入れ、エージェントは `set-token` を打たず、そのファイルを開かず、値を読まない・書かない・出さない
(有る無しと権限は `claude-account check <名前>`・`pjp notion-profile show` で見る)。わけと守りは dotfiles-private の ADR 082・112 (Windows は ADR 114)。
<!-- @end -->
