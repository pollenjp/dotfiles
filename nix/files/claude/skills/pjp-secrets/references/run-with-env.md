<!-- @host: onePassword -->
# 参照を `.env` に書いて起こす

## 参照を ID の形に直す

参照は ID の形 (`op://<vault の ID>/<項目の ID>/[<セクションの ID>/]<欄の ID>`) で書く。名前の参照は、アプリで vault・項目・欄の名前を変えると
切れて program が起きなくなる。項目を別の vault へ移すと ID も変わるので、参照を取り直して `.env` を直す。

`pjp-op-ref --reason "<何のために読むか>" "<参照>" ["<参照>"…]`

- 渡した順に ID の参照を 1 行ずつ出す (値は出さない)。承認は項目ごとに 1 回なので、参照は全部並べて 1 回で打つ
- 欄やセクションが見つからない・同じ名前で 2 つ以上あると、参照と件数を出して止まる。件数をユーザーに伝え、参照を確かめてもらう (2 つ以上なら
  セクションを足した参照をもらう)
- 空白のある ID は pjp-op-ref が stderr で知らせるので、`.env` で `"…"` で囲む

## `.env` に参照を足して起こす

1. `.env` に参照を足す。既にある `.env` は Read・Edit で開かず (平文が入っていれば会話に入る)、Bash で足す (`<…>` は ID の参照に置き換える):

   ```sh
   touch .env && sed -i -E '/^[[:space:]]*(export[[:space:]]+)?NEWS_API_PASSWORD[[:space:]]*=/d' .env && sed -i -e '$a\' .env && printf '%s\n' 'NEWS_API_PASSWORD=op://<vault の ID>/<項目の ID>/<欄の ID>' >>.env
   ```

   `sed -i -e '$a\'` は、末尾に改行の無い `.env` に改行を足す (落とすと前の行とつながり、両方の変数が壊れる)。空白のある参照は `"…"` で囲む
2. `git check-ignore -q .env` で git に載らないかを見る。載るなら `.gitignore` に足す。もう追跡されていれば `git rm --cached .env` を提案し、平文が
   commit されたことがあれば値の作り直しを勧める
3. 起こす: `pjp-op-env --reason "<何のために何を読むか>" -- <実行ファイル> [引数…]` (今の dir の `.env` を読む。別のファイルは `--env-file <path>`)。
   Bash の timeout は 600000。常駐する program は `run_in_background` で起こし、出力を読んで承認が通ったか (pjp-op-env の 1 行か、op の誤りと終了コード) を確かめる
4. 確かめるときも値は出さない (SKILL.md の「値を見ずに確かめる」)

## 既にある `.env` の名前の参照を ID に直す

1. `pjp-op-env --dry-run` で名前と参照を見る (`.env` を開かない)
2. 名前の参照を全部並べて pjp-op-ref を 1 回打つ
3. 名前ごとに、上の 1 と同じく sed で行を消して printf で足す。`.env` を読んで書き換える script は書かない (平文の値の行に触れうる)
4. `pjp-op-env --dry-run` で、参照が ID の形になったかを見る。解けるかは、次に program を起こすときに分かる

## program の書き方

- 環境変数を読むだけにし、op を呼ばない。repo の script に `op --reason …` を書かない (`--reason` は wrapper (op-reason) にだけある。
  `pjp-op-env --reason` は書いてよい)。CI では CI のシークレットを環境変数で渡せばそのまま動く
- 起こすのは実行ファイルそのもの。`cargo run`・`npm run` は build の script や依存のコードにも値を渡すので、build してから
  `pjp-op-env … -- ./target/release/<名前>` で起こす (`pjp notion-profile exec` も同じ)
- Notion の API キーを読む program は、`NOTION_API_TOKEN` を環境変数からだけ読み、自分で `.env` を読まない・値を表示しない・ログやファイルに
  書かない。無ければ「`pjp notion-profile exec -- …` で起こす」と言って止まる作りにする
- program が自分で `.env` を読む作り (dotenvy・python-dotenv) でも、既にある環境変数を上書きしない既定なら pjp-op-env の値が勝つ。上書きする
  設定 (`override=True` など) は外す
- 値が `op://` で始まっていたら「参照が解かれていない (pjp-op-env を通さずに起こした)」と言って止まる作りにすると、原因がすぐ分かる

## 人が承認できない処理 (cron・予定タスク)

- 専用の vault にその処理の項目だけを置き、その vault だけを読める service account の token で動かす (service account は Private の vault を
  読めないので、無人で使う見込みの項目は最初から専用の vault に置く)
- token もシークレット。ユーザーに 1Password で発行してもらい (入れる器は `new-item.md` のとおり Claude が作る)、会話に貼らせない。置き場 (権限 600 の
  ファイル・systemd の `LoadCredential=` など) はユーザーと決め、crontab の行や unit の `Environment=` に書かない。token のファイルはユーザーが自分の
  端末で書く (Claude は読まない・書かない)
- script で token を読んで起こす: `OP_SERVICE_ACCOUNT_TOKEN=$(<"$HOME/.config/<名前>/op-token") exec pjp-op-env --reason "<理由>" --env-file <絶対パス> -- <実行ファイル>`
  (token は op にだけ渡り、program には渡らない。承認の画面は出ない)
- cron は PATH が短く cwd も決まらないので、script で PATH (`~/.nix-profile/bin`) と cwd を決める。登録の前に、cron に近い環境
  (`env -i HOME="$HOME" PATH=/usr/bin:/bin <script>`) で `-- true` を起こし、承認の画面を出さずに解けるかを確かめる。`crontab -l` は昔の行の
  平文を出しうるので、中身を出さずに行を足す
<!-- @else -->
# 参照を .env に書いて起こす

このホストは 1Password を使わない (dotfiles のホストの設定)。
<!-- @end -->
