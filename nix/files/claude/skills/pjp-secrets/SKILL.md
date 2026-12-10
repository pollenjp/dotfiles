---
name: pjp-secrets
description: >-
  シークレット (API キー・パスワード・token・秘密鍵) を扱うときに読む。値が要る program を起こす・試すとき、
  .env・設定ファイル・CI・cron・systemd に認証情報を書くとき、ユーザーにパスワードや token を設定・入力して
  もらいたくなったとき、ユーザーに 1Password に値を置いてもらう・項目を作ってもらいたくなったとき (器はエージェントが聞かずに作る)、
  外のサービスの管理画面で key・token を発行してもらうとき (Claude in Chrome や Antigravity の /browser で発行の直前まで開くかを聞く・案内する)、
  ユーザーが会話に値を貼ったとき、.env の中身を確かめたくなったとき、平文のシークレットを
  repo・ファイル・ログで見つけたとき、op (1Password CLI) の run・read・inject・item create・item get・item list・item delete を打とうとしたとき、
  1Password の参照 (op://…) をもらった・.env の参照を ID の形に直したいとき、エージェントが作った 1Password の項目を一覧したいとき、
  1Password に項目を作るとき (項目の種類 (category) の API 認証情報・パスワードなどを選ぶとき・種類を誤って作り直すときも)、
  1Password の項目のメモ (notesPlain) に説明と権限 (その値で何ができるか) を書くとき・token の権限 (scope・role) を変えたとき・
  既にある項目のメモが空だ・権限が書かれていないと気づいたとき、1Password の無いホスト (SSH 先の Linux など。
  op が無い・pjp-op-env が無い) で値をファイルに置くしかないと思ったときに使う
---

# pjp-secrets

シークレットの値は 1Password にだけ置き、会話・ファイル・端末に出さない。`.env` には `op://vault/項目/欄` の参照だけを書き、
program は `pjp-op-env` が起動のときに 1 回の op で値を解いて環境変数で渡す。参照は `pjp-op-ref` で ID の形
(`op://<vault の ID>/<項目の ID>/[<セクションの ID>/]<欄の ID>`) に直してから書く。

どのホストも 1Password を使うとは限らない。dotfiles がホストの設定 (1Password を使うか) を控えのファイルに書き、1Password を使わない
ホストでは 3 つの決まりのうち 2 (ファイルに平文で書かない) だけを努力義務にする。1 と 3 はどのホストでも必須。見分け方と、努力義務で
守る条件は下の「1Password の無いホスト」。控えが無い・読めないホストは 1Password のあるホストとして扱う (必須)。

**決まりの字面を外れることは、決まりの意図を外れること。** 「本人が頼んだから」「今回だけ」「伏せれば見てよい」で崩さない。

## 3 つの決まり

1. **値を会話に貼らせない。** 「ここに貼って」「.env に書いて」と頼まない。参照 (`op://…`) だけをもらう
2. **値をファイルに平文で書かない。** `.env`・設定・script・crontab・systemd の unit・commit・チケット・cc-page のどれにも。
   1Password の無いホストでは努力義務で、平文を避ける手が無いときだけ、条件を守って local のファイルに置いてよい (下の
   「1Password の無いホスト」)。commit・チケット・cc-page・ログ・crontab の行・systemd の unit の `Environment=` は、どのホストでも書かない
3. **値を端末に出さない。** `op read` の素の出力・`cat .env`・Read で `.env` を開く・`env`・`printenv`・`echo $KEY`・`set -x` を打たない。
   値から作ったもの (長さ・hash・一致の比較) も出さない。値を `KEY=値 command` や引数に書かず、`pjp-op-env … --`・
   `pjp notion-profile exec … --` の後ろは実行ファイルとその引数だけにする (`sh -c` で値を展開しない)

**1Password に項目を作るときは、必ずメモ (`notesPlain`) に説明を書く (ユーザーの決まり)。** 種類 (API 認証情報・パスワード・ほか) に
よらず、一時的な項目 (🚧) でも、エージェントが op で作るときも、逃げ道でユーザーにアプリで作ってもらうときも。メモが空だと、後から
一覧を見た人が何の項目か分からず、消してよいかも決められない。**メモには、その値の権限 (その値で何ができるか・どこまで届くか)
を必ず書く。** 権限が分からないと、漏れたときに何が起こりうるか・消してよいかを決められない。書く中身と打つ形は下の「項目のメモ」。

**例外: Claude Code の token のファイル。** `~/.config/claude-accounts/<名前>.env` (Windows は `%USERPROFILE%\.config\claude-accounts\<名前>.env`) の
`CLAUDE_CODE_OAUTH_TOKEN` は、ユーザーの決定 (2026-11-19) でローカルに値を置く (Linux は権限 600 の平文、Windows は DPAPI の暗号文。`op://…` の
参照も置ける)。素の claude (`~/.claude`) の token は名前 `default` (`default.env`。ホストの宣言 `dotfiles.claude.tokens.default` のある
ホストだけ)。既定のアカウント (`personal`・`work`) も、ホストの宣言 (Linux は `dotfiles.claude.tokens.<名前>`、Windows はホストの値の
`[claude.tokens.<名前>]`) があれば、そのホストでは token (`<名前>.env`) で起きる。値はユーザーが自分の端末で入れ
(`claude-account set-token <名前>`。宣言の `item` に 1Password の参照があれば、Windows のハブで `pjp token-push` を打って全ホストへまとめて
入れられる)、Claude は `set-token` を打たず (`pjp token-push` は `--dry-run` だけ)、そのファイルを開かず (Read・cat も)、値を読まない・書かない・
出さない (確かめるのは `claude-account check <名前>`・`claude-account audit` で、有る無しと権限と入れてからの日数だけ。入れた時刻の控え
`~/.local/state/claude-accounts/tokens.json` は値を持たない)。どのホストのどのアカウントにどの token を
置いたかは、ホストの設定 (Linux は dotfiles の `dotfiles.claude.tokens`、Windows は dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` の
`[claude.tokens.<名前>]`) で宣言する。わけと守り・漏れたときは dotfiles-private の ADR 082 (`docs/adr/082_claude_token_accounts_*`)、宣言と
棚卸し・回し方は ADR 123 (`docs/adr/123_claude_token_watch_*`)。

**例外: Notion の API キー。** `~/.config/pjp/env` (`$XDG_CONFIG_HOME` があれば `$XDG_CONFIG_HOME/pjp/env`。Windows は
`%USERPROFILE%\.config\pjp\env`) の `PJP_NOTION_TOKEN_<名前>` (名前を大文字にし、`-` を `_` にする) は、ユーザーの決定 (2026-11-26。
Windows は 2026-11-27) でローカルに値を置く (Linux は権限 600 の平文、Windows は継いだ ACL で本人と SYSTEM・Administrators だけが読める平文。
元の値は 1Password)。どのホストがどのプロファイルにどの種類 (integration の API キー・個人用アクセストークン) を使うかは、ホストの設定
(Linux は dotfiles の `dotfiles.notion.tokens`、Windows は dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` の
`[notion.tokens.<名前>]`) で宣言する。値はユーザーが自分の端末で入れ (`pjp notion-profile set-token <名前>`。宣言の `item` に 1Password の
参照があれば、Windows のハブで `pjp token-push` を打って全ホストへまとめて入れられる)、Claude は `set-token` を打たず (`pjp token-push` は
`--dry-run` だけ)、そのファイルを開かず (Read・cat も。`grep` で行を出さない)、値を読まない・書かない・出さない (確かめるのは
棚卸しの skill・setup の知らせ (Windows は runner の notion-tokens)・`pjp notion-profile show`・`pjp notion-profile check` で、有る無しと権限と
日数と通るかだけ)。わけと守り・回し方は dotfiles-private の
ADR 112 (`docs/adr/112_notion_api_token_local_*`。Windows は ADR 114)。

**Notion の API キーを repo の道具に渡す (`pjp notion-profile exec`)。** 上の例外の値は、ntn (`pjp ticket`・`pjp notion-profile ntn`)
だけでなく、`pjp notion-profile exec` で起こす repo の道具 (script などの program) にも渡してよい。道具が API キーを環境変数
`NOTION_API_TOKEN` から読むなら、道具のために `.env` の参照も 1Password の項目も用意せず (op も承認も要らない)、`exec` で起こす。
値は `exec` が読んで子の環境に入れるだけなので、Claude も打ってよい。打ち方: `pjp notion-profile exec -- python3 tools/publish.py`
(bash でも PowerShell でも同じ字面)。

- `exec` は cwd の repo で決まるプロファイルの `PJP_NOTION_TOKEN_<名前>` を `NOTION_API_TOKEN` に詰めて起こす。環境に `NOTION_API_TOKEN` が
  既にあれば (repo の devShell が `.env` を読んだなど)、それをそのまま渡す。環境の `PJP_NOTION_TOKEN_*` は、使うプロファイルの分も子に渡さない
- option の `--cwd DIR` は `--` より前に書く。変わるのは宛先を決める場所だけで、子は今のディレクトリで動く
- 渡した値は、起こしたコマンドと、それが読み込むライブラリ・起こすプロセスにも届く。信頼するコード (自分やチームが書いて取り込んだもの) の
  道具にだけ使う。clone しただけの他人の repo・他人の PR の branch の道具は、起こす前にユーザーに聞く (規則に当たらない clone でも、
  このマシンに既定のプロファイルがあれば、その API キーが渡る)
- `--` の後ろは実行ファイルとその引数だけにする (3 つ目の決まり)。値を出しうるもの (`env`・`printenv`・`set`・`sh -c`・環境を出す
  `python3 -c`・環境や設定を表示する option・HTTP の header を出す `--verbose`) を起こさない (`exec` は子が出した値を止められない)。
  `npm run`・`cargo run` でも起こさない (下の「program の書き方」)
- このマシンに API キーが無い (ntn login だけの) と、`exec` は起こさずに止まる。ユーザーに `pjp notion-profile set-token <名前>` で
  入れてもらう (上の段のとおり Claude は打たない)。あるか・通るかは下の「値を見ずに確かめる」、`exec` の無い古い配布は下の「マシンの違い」
- わけと守りは dotfiles-private の ADR 133 (`docs/adr/133_notion_profile_exec_*`)。終了コードと Windows での動きは skill pjp-notion-profile の
  「repo の道具に API キーを渡す」

ほかのシークレットは上の決まりのまま。

## 1Password の無いホスト (決まり 2 を努力義務にする)

1Password を使わないホスト (SSH 先の Linux・グループ minimum の PC など) では、値を 1Password に置けず、決まり 2 を守る手段が無い
(ユーザーの決定 2026-12-10)。そのホストでは決まり 2 だけを努力義務にする。決まり 1 (会話に貼らせない) と 3 (端末に出さない) は
どのホストでも必須のまま。

### 見分け方 (ホストの設定の控え)

| 置き場 | 書くもの | 書く元 (ホストの設定) |
| --- | --- | --- |
| Linux・WSL・macOS: `~/.local/state/dotfiles/one-password.json` | home-manager (`~/dotfiles/setup --update`) | `dotfiles.onePassword.enable` (WSL は Windows の 1Password を使うか) |
| Windows: `%USERPROFILE%\.local\state\dotfiles\one-password.json` | runner (`dotfiles apply` の手順 `one-password`) | ホストの値の `[tools] onePassword` (op・op-reason を入れる switch。デスクトップアプリの `windowsOnePassword` は見ない) |

- 中身は `{"enable":true}` か `{"enable":false}` の 1 行で、シークレットを持たない。`cat ~/.local/state/dotfiles/one-password.json`
  (PowerShell は `Get-Content $HOME\.local\state\dotfiles\one-password.json`) で見てよい
- `enable` が真偽値の `false` のときだけ、1Password の無いホストとして扱う。ファイルが無い・読めない・JSON でない・`enable` が `true`
  か真偽値でないときは、1Password のあるホスト (決まり 2 は必須)。控えの無いホストは dotfiles が古いか dotfiles の外のマシンで、
  緩めたいならユーザーに dotfiles を新しくしてもらう (Linux は `~/dotfiles/setup --update`、Windows は `dotfiles --self-update apply`)
- `command -v op` の有無では決めない (op が無くても控えが true なら必須のまま。op を入れるか、ユーザーに渡し方を聞く。下の「マシンの違い」)。
  会話の途中で控えを書き換えない・自分で作らない (ホストの設定を変えるのはユーザー)

### 努力義務の中身

1. **まず平文を避ける手を探す。** 次のどれかで済むなら、ファイルに置かない:
   - そのマシンで op が使える (サインインできる) なら、上の手順 (1Password と参照・pjp-op-env か、無ければユーザーに渡し方を聞く)
   - CI で動かすものは CI のシークレットに置き、環境変数で渡す
   - 今だけ動かすなら、ユーザーが自分の端末で `read -s` して渡す (下の「ユーザーが会話に値を貼ったとき」の形)
   - 道具が自分のログインで資格情報を持つなら、それを使う (`gh auth login`・`ntn login` など。値はユーザーがその道具に入れる)
2. **避けられないときは、local のファイルに置いてよい。** 条件を全部守る:
   - 値はユーザーが自分の端末で書く。エージェントは値を見ない・書かない (そのファイルを Read・cat・grep で開かない。確かめるのは、
     ファイルの有る無し・権限・git に載らないかだけ)。器 (空のファイル・権限・`.gitignore`) はエージェントが用意してよい
   - 権限は 600 (Linux は `install -m 600 /dev/null <file>` で空のファイルを作る。置くディレクトリも本人だけが入れる形 (700) にする)。
     Windows は本人 (と SYSTEM・Administrators) だけが読める ACL (`%USERPROFILE%` の下は継いだ ACL でそうなる。共有のフォルダに置かない)
   - git に載らない。repo の中に置くなら `git check-ignore -q <file>` で確かめ、載るなら `.gitignore` に足す (もう追跡されていれば
     `git rm --cached <file>` を提案する)。置けるなら repo の外 (`~/.config/<名前>/` など) に置く
   - 置き場所をチケットに残す (`pjp ticket note TKT-n "…" --detail "<ファイルのパス>・<変数の名前>・<何の値か>"`。値は書かない)。チケットの
     無い会話では、ユーザーへの報告に置き場所を書く
3. ユーザーに書いてもらう形 (別の端末で打ってもらう。入力は画面にも履歴にも残らない。fish でも動くよう bash で包む):
   `bash -c 'umask 077 && read -rsp "値: " v && printf "%s=%s\n" KABU_API_PASSWORD "$v" >>"$HOME/.config/kabu-bot/env"'`
   (エディタで書いてもらってもよい。書いたと言われたら、権限と git に載らないかだけを確かめる)
4. program へは環境変数で渡す。program が自分でそのファイルを読む作り (dotenv) にするか、値を出さずに読み込む script
   (`set -a && . <file> && set +a && exec <実行ファイル>`) で起こす。`set -x`・`env` を挟まない (決まり 3)

- 守りの理由: 1Password の無いホストで「平文は一切だめ」にすると、ユーザーが手で平文を書いて場所も残らないか、値を会話に貼る
  方へ流れる。条件つきで置き場を決め、チケットに場所を残す方が、後で 1Password に移す・作り直すときに辿れる
- 1Password の無いホストでも、決まり 1 と 3・下の「ユーザーが会話に値を貼ったとき」はそのまま。commit・チケット・cc-page・ログ・crontab の行・
  systemd の unit の `Environment=` には書かない (unit は `EnvironmentFile=` で権限 600 のファイルを指す)

## 新しくシークレットが要るとき

repo の道具に、このマシンのプロファイルの Notion の API キー (上の例外の値) を渡すだけなら、この手順は使わない (道具のための項目も
`.env` の参照も作らない)。program を `NOTION_API_TOKEN` を読む作りにし、上の `pjp notion-profile exec` で起こす。

1. program が読む環境変数の名前を決める (program は環境変数を読むだけで、op を呼ばない)
2. **項目 (器) は Claude が op で作る。作ってよいかをユーザーに聞かない** (ユーザーの決まり)。ユーザーに 1Password に値を
   置いてもらう場面 (外のサービスが発行する API キー・auth key・token など) でも、空の器は Claude が作り、ユーザーに頼むのは
   「アプリでその項目の欄に値を貼る」ことだけにする。ユーザーにアプリで項目を作ってもらわない。
   - 作る前に、どの vault にどの題・どの種類で作るかを 1 行で伝える (知らせるだけで、答えは待たない)。vault は同じ用途の参照が
     使っている vault を選ぶ。cron などで無人で動かす見込みがあれば専用の vault にする (下の「人が承認できない処理」)。手がかりが
     無ければ `Private`
   - 打つと 1Password の承認の窓が出る (WSL の op-reason)。窓が通らなかった (時間切れ・閉じられた・拒否。ユーザーが席を外して
     いるなど) ときだけ、「いま打ち直してよいか」をユーザーに聞いてターンを終え、よいと言われてから 1 回打ち直す。聞かずに繰り返さない
     (下の「理由と承認」)
   - 用が済んだら消す項目は、題の頭に `🚧 ` を付ける (下の「一時的な項目」)。エージェントが op で作る項目なので、題の頭に
     `🤖 ` (一時的なら `🤖🚧 `) を付け、タグ `ai-agent` を付ける (下の「エージェントが作る項目」)
   - **どの種類でも、JSON にメモ (`notesPlain`) の欄を入れ、説明を書いて作る** (下の「項目のメモ」。何の値か・**権限 (その値で
     何ができるか・効く範囲)**・どこが使うか・いつ何の作業で作ったか・消すとどうなるか・回し方。一時的なら使った後に消すこと)。
     下の雛形の `<…>` を埋める

   **項目の種類 (category) は中身で選ぶ** (下の「項目の種類の選び方」)。種類は作った後に変えられない:
   - 外のサービスが発行した API キー・token (Notion の API キー・`claude setup-token` の token・Tailscale の auth key・GitHub の PAT
     など): API 認証情報 (`API_CREDENTIAL`。欄は `credential`)。値は空の器で作り、ユーザーがアプリで値を入れる。メモ (`notesPlain`) に、
     下の「項目のメモ」の説明を書く。出力の JSON から vault と項目の ID だけを抜いて、
     ID の形の参照を 1 行出す (作った直後の `credential` は空なので、値は出ない):
     `printf '%s' '{"title":"🤖 <名前>","category":"API_CREDENTIAL","fields":[{"id":"credential","type":"CONCEALED","label":"credential","value":""},{"id":"notesPlain","type":"STRING","purpose":"NOTES","label":"notesPlain","value":"何の値か: <…>\n権限: <scope・role の名前と中身・効く範囲・できること / できないこと>\n使う所: <repo>/<ファイル> の <環境変数の名前>\n作った時: <YYYY-MM-DD> <作業>\n消すと: <…>\n回し方: <…>"}]}' | op --reason "<理由>" item create --vault "<vault>" --tags ai-agent --format json - | jq -r '"op://\(.vault.id)/\(.id)/credential"'`
   - Claude が生んでよいパスワード (ローカルの DB のパスワードなど): パスワード (`PASSWORD`。欄は `password`)。1Password の中で生む。
     メモ (`notesPlain`) に、下の「項目のメモ」の説明を書く (`password` の欄は空で渡し、`--generate-password` が埋める)。
     出力には生んだ値が入るので、捨てる (`--format json` で ID を抜かない。参照は 3 の pjp-op-ref で ID にする):
     `printf '%s' '{"title":"🤖 <名前>","category":"PASSWORD","fields":[{"id":"password","type":"CONCEALED","purpose":"PASSWORD","label":"password","value":""},{"id":"notesPlain","type":"STRING","purpose":"NOTES","label":"notesPlain","value":"何の値か: <…>\n権限: <この値で入れる先と、そこでの権限 (例: DB の role)。それ自体が権限を持たない値ならそう書き、届くものを書く>\n使う所: <repo>/<ファイル> の <環境変数の名前>\n作った時: <YYYY-MM-DD> <作業>\n消すと: <…>\n回し方: <…>"}]}' | op --reason "<理由>" item create --vault "<vault>" --tags ai-agent - --generate-password=letters,digits,32 >/dev/null`
   - ほかの種類 (下の「項目の種類の選び方」の表の 3 行目): `op item template get <種類>` で見た欄に、同じ形のメモの欄
     `{"id":"notesPlain","type":"STRING","purpose":"NOTES","label":"notesPlain","value":"<説明>"}` を `fields` に入れて作る
     (テンプレートに `notesPlain` があれば、その `value` に書く)

   (op は stdin が端末でないとそこから項目のテンプレートを読むので、Claude の Bash では最小の JSON を流して `-` を付ける。
   `</dev/null` だと「invalid JSON in piped input」で、承認の後に落ちる。op が wrapper の op-reason でない
   マシン (素の op) では `--reason` を外す。jq が無ければ API 認証情報の器も出力を捨て、参照は 3 の pjp-op-ref で ID にする)

   作ったら、ユーザーには「1Password のアプリで vault `<vault>` の項目 `🤖 <名前>` を開き、欄 `credential` に値を貼って保存して
   ください」とだけ頼み、貼ったと言われてから先へ進む (参照を貼ってもらう往復は要らない。空の欄も op は解くので、`-- true` では
   入れたかは分からない)。

   **発行の直前までブラウザ操作で開くかを聞く・案内する (ユーザーの決まり)。** 値を外のサービスの web の管理画面で発行してもらうとき
   (Tailscale の auth key・GitHub の PAT・各種の API キーなど) は、器を作るのと一緒に、既定で発行の直前 (ボタン 1 つで発行できる所)
   までブラウザ操作で用意できるかをユーザーに聞く・案内する。器は聞かずに作り、聞く・案内するのはこちらだけ。使い方はエージェントで
   変わる:
   - **Claude Code:** これまでどおり「Claude in Chrome で発行の直前まで開きましょうか」と聞く。よいと言われたら、Claude in Chrome で
     管理画面を開き、発行の欄 (説明・期限・権限・タグなど) を全部埋めて、**発行のボタンを押さずに止まる**。hc のハブの会話では、
     Claude in Chrome を使う子 (`--chrome`) を立てて任せる (立て方は skill `pjp-hc-child` の `references/chrome.md`)
   - **Antigravity CLI (`agy`):** 標準の `/browser` コマンド (`browser` subagent。Chrome DevTools MCP 経由で同じマシン上のローカル
     Google Chrome に接続) で同じ操作ができる。必要な前提: (1) 同じマシン上で Google Chrome v144 以上が起動していること、(2) Chrome で
     `chrome://inspect/#remote-debugging` を開き「Allow remote debugging for this browser instance」を ON にすること、(3) 同じマシンの
     `PATH` に Node.js (`npx`) があること、(4) 初回接続時に Chrome の確認ダイアログで 60 秒以内に「Allow」を押すこと。`/browser` は
     ユーザー専用のスラッシュコマンドでエージェント自身からは起動できないため、管理画面の URL・入力する項目・発行ボタンを押さずに止まる
     指示をまとめた、そのまま打てる 1 文 (例: `/browser <管理画面の URL> を開き、<説明・期限・権限・タグなど> を入力して、発行ボタンは押さずに止まってください。ログイン画面が出たらログインせずに止まってください`) を添えてユーザーに提案・案内する。ローカル Chrome に
     しか接続できないため、hc のハブの会話では子を立てず、ローカルのハブ (`agy`) 自身がユーザー起動の `/browser` で進める
     (エージェントごとの整理は skill `pjp-hc-child` の `references/chrome.md`)
   - **共通の守り (どのエージェントでも):**
     - ログインはユーザーがする (ログイン画面・2 段階認証・CAPTCHA が出たら操作せず止まってユーザーに頼む)
     - 発行の欄を全部埋めて、**発行のボタンを押さずに止まる**
     - 埋めた権限の欄 (scope・role・効く資源・期限) の中身は、器のメモ (`notesPlain`) の「権限:」の段に写す (器を作る前に埋める
       中身が決まっていれば作るときに書き、後で決まったら下の「項目のメモ」のとおりユーザーにアプリで貼ってもらう)。ユーザーが
       画面で権限を変えたら、変えた中身を聞いてメモを直す
     - **ユーザーが発行のボタンを押した後は、そのタブを一切読まない** (screenshot・スナップショット・ページの文や DOM の取得・要素を
       探す操作など。発行された値が会話に写る)。ユーザーが値を器に貼ったと言ったら、画面を読まずにタブを閉じる (あるいはユーザーに
       閉じてもらう)
   - **使えないとき (Codex CLI・前提未整備・断られたとき):** 組み込みのブラウザ操作が無い (Codex CLI など)・前提が整っていない
     (拡張がつながらない・Chrome v144 未満や remote debugging が OFF・`npx` が無い・リモート SSH 先の `agy` でローカル Chrome が無い・
     skill の一覧に `pjp-hc-child` が無いハブなど)・ユーザーに断られたときは、管理画面の URL と手順 (メニューの名前・選ぶ値) を文で
     伝えてユーザーに手動で発行して器に貼ってもらう

   **逃げ道 (op を打てない・器を作れないときだけ):** op が無い・承認を打ち直しても通らない・作れる vault が無いなどで器を作れない
   ときは、ユーザーに 1Password のアプリで項目を作って値を入れてもらう。種類 (「API 認証情報」「パスワード」など) を中身に合わせて
   伝え、題は 🤖 を付けずに (人が作る項目なので) そのまま写せる字面で伝える (一時的なら `🚧 <名前>`)。メモ (アプリの
   「メモ」の欄) に入れる説明も、下の「項目のメモ」の中身を Claude が書き、そのまま写せる字面 (コードブロック) で渡す。
   作ったと言われたら、メモも入れたかを確かめる
3. 参照を ID の形で手に入れる。最後の欄は種類で変わる (API 認証情報は `credential`、パスワードは `password`):
   - Claude が API 認証情報の器を作ったとき: 2 の雛形が出した `op://<vault の ID>/<項目の ID>/credential` をそのまま使う
     (4 の pjp-op-ref は要らない。通してもよい)
   - Claude がパスワードの項目を作ったとき (出力を捨てたとき): vault・題・欄の名前で書いた参照 (`op://<vault>/🤖 <名前>/password`) を
     4 の pjp-op-ref に通す
   - ユーザーがアプリで作ったとき (逃げ道): 参照だけをもらう。アプリの欄のメニュー「Copy Secret Reference」で取れる
     (`op://Private/kabu-station/password` のような名前の形。名前に使えない文字のある部分だけが ID になる)
4. 参照を ID の形に直す (3 で ID の参照を組めなかったとき): `pjp-op-ref --reason "<何のために読むか>" "<参照>" ["<参照>"…]`。ID の参照を渡した順に 1 行ずつ出す
   (値は出さない。op の出力から ID だけを抜き出す)。ID にするわけ:
   - 名前は 1Password のアプリで変えられ、変えると名前の参照は切れる (`.env` を直すまで program が起きない)。項目の ID が変わるのは、
     項目を別の vault へ移したときだけ
   - ID は英小文字と数字なので、空白や記号のある名前でも `.env` で引用符で囲まずに済む (作りつけのセクションの ID の `add more`
     のように空白のあるものは、pjp-op-ref が stderr で知らせるので `"…"` で囲む)
   - WSL の承認の窓では、ID の参照は押すと 1Password のアプリでその項目が開く。承認の前に、読む項目をアプリで確かめられる
     (名前の参照は開けない)

   承認は項目ごとに 1 回出る (同じ項目の参照はまとめて 1 回なので、参照は全部並べて 1 回で打つ)。Bash の timeout は 600000 にする。
   欄やセクションが見つからない・同じ名前で 2 つ以上あると、参照と件数を出して止まる (件数をユーザーに伝え、参照を確かめてもらう。
   2 つ以上ならセクションを足した参照をもらう)。pjp-op-ref が無いマシン (古い dotfiles) では、名前の参照のまま書いてよい
5. `.env` に参照を足す。既にある `.env` は Read・Edit で開かず (平文が入っていれば会話に入る)、Bash で足す:
   `touch .env && sed -i -E '/^[[:space:]]*(export[[:space:]]+)?KABU_API_PASSWORD[[:space:]]*=/d' .env && sed -i -e '$a\' .env && printf '%s\n' 'KABU_API_PASSWORD=op://<vault の ID>/<項目の ID>/<欄の ID>' >>.env`
   (`<…>` は 4 で出た ID の参照に置き換える。`sed -i -e '$a\'` は、末尾に改行の無い `.env` に改行を足し、足す行が前の行に
   つながらないようにする)。空白のある参照は `"…"` で囲む。`git check-ignore -q .env` で git に載らないかも見る
   (載るなら `.gitignore` に足す。もう追跡されていれば `git rm --cached .env` を提案し、平文が commit されたことがあれば作り直しを勧める)
6. 起こす: `pjp-op-env --reason "<何のために何を読むか>" -- <実行ファイル> [引数…]` (今の dir の `.env` を読む。別のファイルは
   `--env-file <path>`)。Bash の timeout は 600000 にし (承認を待つ間に止められないよう)、常駐する program は `run_in_background`
   で起こし、出力を読んで承認が通ったか (pjp-op-env の 1 行か、op の誤りと終了コード) を確かめる
7. 確かめるときも値は出さない (下の表)

## 一時的な項目 (題の頭に 🚧)

用が済んだら消す項目 (使い切りの key・作業の間だけ使う値・試しの値など) は、題の頭に `🚧 ` (🚧 と半角の空白) を付ける。
例: `🚧 deploy-token-staging`・`🚧 tailscale-auth-key-<machine>`。program がずっと読む値 (常駐する bot の API キー・使い続ける DB の
パスワードなど) には付けない。

- わけ: 1Password の一覧で一時的なものと分かり、片付けやすい (検索に 🚧 を打てば、一時的な項目だけが並ぶ)
- 一時的でも、メモ (`notesPlain`) は必ず書く (下の「項目のメモ」)。ほかの項目と同じ中身に、いつ・何が済んだら消すかを足す
- Claude が op で作る (ふつうはこれ。上の 2) ときは、JSON の `title` を `🤖🚧 <名前>` にし、メモに説明と使った後に消すことを書く
  (🤖 は下の「エージェントが作る項目」)。逃げ道でユーザーにアプリで作ってもらうときは、題を `🚧 <名前>` に、メモを下の「項目のメモ」の
  説明にするよう、どちらもそのまま写せる字面で伝える
- 参照は ID の形で書く・渡す。参照の名前に使える字は英数字・`-`・`_`・`.`・空白だけで、ほかの字を含む部分は ID で書くので、
  題に 🚧 や 🤖 があると名前の形 (`op://<vault>/🚧 <名前>/<欄>`) は op で解けない。Claude が作った API 認証情報の器は、2 の雛形が
  作った出力から ID の参照を組む。出力を捨てた項目 (パスワード) は vault・題・欄の名前で書いた参照を、ユーザーが作った項目は
  Copy Secret Reference (印のある題の部分は自動で ID になる) を、上の 4 の pjp-op-ref に通す (pjp-op-ref は題で項目を引くので、
  印のある題のままでよい)。pjp-op-ref が無いマシン (下の「マシンの違い」) で出力を捨てた項目は、ユーザーに Copy Secret Reference で
  参照をもらい、そのまま書く (印のある題の部分は ID になっているので解ける)
- 一時的のつもりがずっと使うことになったら、題から 🚧 だけを外す (アプリで題を変えてもらう。Claude が作った項目は
  `🤖🚧 <名前>` を `🤖 <名前>` にし、タグ `ai-agent` は残す)。ID の参照は題を変えても切れない
- 用が済んだら (key を使い終えた・作業や試しが済んだ)、その項目を消すかをユーザーに聞く。`.env` などに書いた参照の行も、
  一緒に消すかを聞く。消すのは、消すと答えをもらってから。アプリで消してもらうか、Claude が ID で消す:
  `op --reason "<理由>" item delete <項目の ID> --vault <vault>` (項目の ID と vault は、参照の 2 つ目と 1 つ目の部分。素の op の
  マシンでは `--reason` を外す)

## エージェントが作る項目 (題の頭に 🤖・タグ ai-agent)

エージェント (Claude・Codex など) が `op item create` で作る項目は、題の頭に `🤖 ` (🤖 と半角の空白) を付け、タグ `ai-agent` を付ける。
一時的な項目 (上の「一時的な項目」) なら題の頭は `🤖🚧 ` (🤖 が先で、絵文字の間に空白を入れない)。
例: `🤖 local-db-password`・`🤖🚧 try-db-postgres`。

- わけ: 題の 🤖 は、1Password のアプリの一覧でエージェントが作った項目と見分ける印。タグは、エージェントが作った項目だけを絞って
  一覧するため (CLI の `op item list --tags ai-agent`・アプリの左の「タグ」の ai-agent)。タグはどのエージェントも同じ `ai-agent` の 1 つ
- 作り方: 上の「新しくシークレットが要るとき」の 2 の形のとおり、JSON の `title` を `🤖 <名前>` (一時的なら `🤖🚧 <名前>`) にし、
  `--tags ai-agent` を付ける。タグは JSON の欄でなく `--tags` の flag で渡す。JSON にはメモ (`notesPlain`) の欄も入れ、説明を書く
  (下の「項目のメモ」。🤖 とタグは誰が作ったかを、メモは何のための項目かを伝える)
- 付けるのは、エージェントが `op item create` で作るときだけ。逃げ道でユーザーがアプリで作る項目 (Claude が作るよう頼んだものも) と、
  `op item edit` で触る既にある項目には付けない (🤖 とタグは「エージェントが作った」印。値を入れたのが人の項目に付けると、一覧の意味が崩れる)
- 参照: 🤖 も 🚧 と同じく英数字でない字なので、名前の形の参照は op で解けない。API 認証情報の器は 2 の雛形が作った出力から ID の
  参照を組む。出力を捨てた項目は、上の「一時的な項目」の参照の段のとおり pjp-op-ref に通して ID の形にする (pjp-op-ref が無い
  マシンでは、ユーザーに Copy Secret Reference で参照をもらう)
- 一時的のつもりがずっと使うことになったら、🚧 だけを外して `🤖 <名前>` にする (タグ `ai-agent` は残す)
- 一覧: `op --reason "<理由>" item list --tags ai-agent` (下の「値を見ずに確かめる」)。アプリなら左の「タグ」から ai-agent

## 項目のメモ (`notesPlain`。必ず書く)

1Password に項目を作るときは、種類によらず・一時的な項目でも、必ずメモ (欄 `notesPlain`。アプリでは「メモ」) に説明を書く
(ユーザーの決まり)。エージェントが作った項目のメモが空で、ユーザーが後から何の項目か分からなかったことがある。題は短い名前に
しかならないので、何のためか・消してよいかはメモで伝える。

**書く中身** (分かるものは全部。1 行 1 項目。**権限の段は必ず書く**):

```text
何の値か: <例: OpenTofu の state を暗号化する passphrase>
権限: <その値で何ができるか。下の「権限の段」>
使う所: <repo>/<ファイル> の <環境変数の名前 (.env の名前)>
作った時: <YYYY-MM-DD> <何の作業で (チケットの ID や作業の名前)>
消すと: <どうなるか (例: state を読めなくなる。消す前に作り直しが要る)>
回し方: <作り直す手順・発行し直す画面>
用が済んだら消す: <一時的な項目だけ。いつ・何が済んだら消すか>
```

**権限の段 (読み飛ばさない)。** メモの中で一番大事な段。きっかけは、API の token の項目のメモに、その token がどの範囲に何をできるかが
書かれていなかったこと。漏れたときの被害・消してよいか・回すときにどこまで同じ権限で作り直すかは、権限が分からないと決められない。

- 付与された権限・scope・role の名前と中身 (名前だけでなく、何ができるか)
- 効く範囲: どの資源・どの範囲に効くか (全体か一部か。例: 1 つの repo だけ・1 つの project の 1 つのバケットだけ・workspace 全体)
- できること・できないこと (読むだけか、書ける・消せるか)
- 強い権限なら、漏れたときに何が起こりうるか (例: 実質管理者・全 repo に push できる・課金の設定を変えられる)
- 権限の正本: どこで決めたか (どの repo のどのファイル (IAM の定義など)・どの管理画面のどの設定)
- 期限があれば期限
- 権限を持たない値 (暗号化の passphrase・署名の鍵など) は「これ自体は権限を持たない」と書き、復号・署名できるもの・ほかの値と
  組み合わせて何に届くかを書く (例: 「これ自体は権限を持たない。state のファイルと合わせると、state に入った認証情報が読める」)
- 権限が分からないときは推測で書かず、「権限: 未確認」と書き、ユーザーに確かめるかを聞く (分かったら下の「直すとき」のとおり直す)

**権限を変えたら、メモも直す。** scope を足した・role を直した・効く範囲を広げた / 狭めた・期限を延ばしたときは、メモの権限の段も
同じ往復で直す (Claude が変えたなら直す中身を、ユーザーが変えたなら変えた中身を聞いて、下の「既にある項目のメモ」のとおり写せる
コードブロックで渡す)。権限の正本 (IAM の定義のファイルなど) を直す PR を出したときも同じ。

- 値そのものと、値から作ったもの (長さ・hash・頭の数文字) は書かない。ほかのシークレット (別の token・パスワード・認証情報の入った URL) も書かない
- 外のサービスの token なら、発行した所 (サービスと画面の名前) も書く
- 雛形の JSON は `printf '%s' '…'` の一重引用符の中なので、説明に `'` を入れない。`"` と `\` は JSON の中で `\"`・`\\` と書き、
  改行は `\n` と書く (`printf '%s'` はそのまま渡し、op が JSON として読んで改行にする)
- 打つ形: エージェントが op で作るときは「新しくシークレットが要るとき」の 2 の雛形 (どの種類も `notesPlain` の欄を入れる)。
  逃げ道でユーザーにアプリで作ってもらうときは、上の中身を埋めた説明をコードブロックで渡し、アプリの「メモ」の欄にそのまま
  貼ってもらう

**既にある項目のメモが空だ・メモに権限が書かれていないと気づいたら** (参照を ID に直すとき・一覧を見たとき・ユーザーに言われた
ときなど)、足すかをユーザーに聞く (足す説明の字面も見せる。権限が分からなければ「権限: 未確認」とし、確かめるかも聞く)。よいと言われたら、**説明をそのまま写せるコードブロックで渡し、ユーザーに 1Password のアプリで
その項目の「メモ」の欄に貼って保存してもらう** (これが既定)。項目は vault と題で伝える。Claude は今のメモを読まない。

**罠: `op item edit` でメモを足さない。** stdin が端末でないと (Claude の Bash・hc exec など)、`op item edit` は stdin を項目の
テンプレートの JSON として読もうとして `invalid JSON provided` で落ちる (`op item create` と同じ罠。WSL の op-reason のマシンでは
承認の窓が通った後に落ちた)。疑似端末 (`script -qec "…" /dev/null`) を付けても直らなかった。stdin に空の JSON (`{}`) や
`</dev/null` を流して逃げない (テンプレートとして読まれ、項目の中身を置き換える恐れがある)

## 項目の種類の選び方 (category)

1Password の項目には種類 (category) があり、種類で欄の形 (参照の最後の欄の名前)・アプリの一覧のアイコン・検索の絞り込みが決まる。
**種類は作った後に変えられない** (アプリでも CLI でも)。作る前に中身で選ぶ。

| 中身 | 種類 (`category`) | 値の欄 | 作り方 |
| --- | --- | --- | --- |
| 外のサービスが発行した API キー・token (Notion の API キー・`claude setup-token` の token・Tailscale の auth key・GitHub の PAT など) | API 認証情報 (`API_CREDENTIAL`) | `credential` | 値は空の器を Claude が聞かずに作り、ユーザーがアプリで値を貼る。メモ (`notesPlain`) に説明と**権限 (scope・効く範囲)**。出力から ID の参照を組む |
| Claude が生んでよいパスワード (ローカルの DB のパスワードなど) | パスワード (`PASSWORD`) | `password` | `--generate-password` で 1Password の中で生む。メモ (`notesPlain`) に説明 |
| ほか (ログイン・SSH 鍵・データベース・セキュアノートなど) | `op item template list` で名前を見て、中身に合うもの | 種類による (`op item template get <種類>` で欄を見る。テンプレートは値を持たない) | 上の 2 つに当たらなければ、作る前に種類と欄をユーザーに伝える (知らせるだけで、許可は求めない)。メモ (`notesPlain`) の欄を入れて説明 |

- **どの種類もメモ (`notesPlain`) に説明と権限を書く** (上の「項目のメモ」。一時的な項目も・逃げ道でユーザーが作る項目も)

- 「新しくシークレットが要るとき」の 2 の雛形は 2 つある。外のサービスの token を PASSWORD の雛形で作らない (一覧とアイコンで
  何の値か分からなくなり、欄も `password` になる)
- 参照の最後の欄は種類で変わる。`.env` に書く参照・pjp-op-ref に渡す参照の欄を、作った種類に合わせる
- 種類を誤ったら: 正しい種類で作り直し (値はユーザーがアプリで入れ直す)、`.env` などの参照を新しい項目の ID の参照に替える。
  古い項目は、ユーザーに聞いてから、アーカイブ (`op --reason "<理由>" item delete <項目の ID> --vault <vault> --archive`。アプリの
  アーカイブから戻せる) か消す (素の op のマシンでは `--reason` を外す)

## 既にある `.env` の名前の参照を ID に直す

1. `pjp-op-env --dry-run` で名前と参照を見る (参照でない値は出ない。`.env` を開かない)
2. 名前の参照を全部並べて `pjp-op-ref --reason "<理由>" "<参照>"…` を 1 回打つ (承認は項目ごとに 1 回)
3. 名前ごとに、上の 5 と同じく sed で行を消して printf で ID の参照の行を足す。`.env` を読んで書き換える script は書かない
   (平文の値の行に触れうる)
4. `pjp-op-env --dry-run` で、参照が ID の形になったかを見る。解けるかは、次に program を起こすときに分かる (起こさずに
   確かめたいときだけ `-- true`。承認が 1 回増える)

## 値を見ずに確かめる

| 知りたいこと | 打つもの | 承認 |
| --- | --- | --- |
| `.env` にどの名前があり、参照か値か・空か、参照が名前の形か ID の形か | `pjp-op-env --dry-run` (参照は出し、参照でない値は出さない) | なし |
| もらった参照の ID の形 | `pjp-op-ref --reason "<理由>" "<参照>"…` (ID だけを出す) | 項目ごとに 1 回 |
| 参照が全部解けるか | `pjp-op-env --reason "<理由>" -- true` (1 つでも解けなければ op の誤りで止まる) | 1 回 |
| エージェントが作った項目の一覧 | `op --reason "<理由>" item list --tags ai-agent` (出るのは ID・題・vault・更新日時の表で、値は出ない。`--format json` は付けない (表に無い欄も出る)。素の op のマシンでは `--reason` を外す)。一時的なものは題の頭の 🤖🚧 で見る | 1 回 |
| program に渡ったか | `pjp-op-env` が起こす前に出す 1 行 (解いた件数と名前) と、program の動き | — |
| Notion の API キーがこのマシンにあるか (`exec` で渡せるか)・通るか | `pjp notion-profile show` の `auth:` の行 (環境の `NOTION_API_TOKEN`・API キー (`PJP_NOTION_TOKEN_<名前>` と置き場所)・ntn login のどれか。値は出さない)・`pjp notion-profile check` (その認証で宛先の workspace が見えるか。ntn login でも通るので、API キーがあるかは `auth:` の行で見る)。`exec` は API キーが無ければ起こさずに止まるので、道具が起きれば `NOTION_API_TOKEN` は渡っている (`auth:` が環境の `NOTION_API_TOKEN` なら、その値) | なし |
| シークレットでない設定 (URL・ポート) の値 | 名前を指して `grep '^KABU_API_URL=' .env` (シークレットでないと分かっている名前だけ。`postgres://user:pass@…`・`?token=`・webhook の URL のように認証情報が入るものはシークレット) | なし |
| 値が正しいか | program の認証の結果で見る (値を見比べない)。program のログに値や受け取った token が出ないよう、HTTP の body を出す debug の log を足して起こさない | 起こすたびに 1 回 |

- 起こすなら `-- true` を前に挟まない (承認が 2 回になる)。`-- true` は、起こさずに参照だけを確かめたいときに使う
- `--dry-run` が「読めない行」で止まったら、出たファイル名と行番号だけをユーザーに伝え、直してもらう (行の中身を見ない)

## program の書き方

- 環境変数を読むだけにし、op を呼ばない。repo の script に `op --reason …` を書かない (`--reason` は WSL の wrapper (op-reason) にだけある
  flag で、ほかのマシンの op では落ちる。CI では CI のシークレットを環境変数で渡せばそのまま動く)
- 起こすのは実行ファイルそのもの。`cargo run`・`npm run` は build の script や依存のコードにも値を渡すので、build してから
  `pjp-op-env … -- ./target/release/<名前>` で起こす (`pjp notion-profile exec` も同じ)
- Notion の API キーを読む program は、`NOTION_API_TOKEN` を環境変数からだけ読み、自分で `.env` を読まない・値を表示しない・ログや
  ファイルに書かない。無ければ「`pjp notion-profile exec -- …` で起こす」と言って止まる作りにする
- program が自分で `.env` を読む作り (dotenvy・python-dotenv) でも、既にある環境変数を上書きしない既定なら pjp-op-env の値が
  勝つ。上書きする設定 (`override=True` など) なら参照の文字列に戻るので外す
- 値が `op://` で始まっていたら「参照が解かれていない (pjp-op-env を通さずに起こした)」と言って止まる作りにすると、起動しない
  ときの原因がすぐ分かる

## 理由と承認

- 理由は、何のために何を読むかを 1 文: `--reason "kabu の bot を起こすのに kabu ステーションの API パスワードを読む"`。
  WSL の承認の窓では、理由の頭に値を渡す program が付き (`[pjp-op-env: <program> に渡す]`)、読む参照はコマンドの下の「読む参照」に
  8 件まで並ぶ (9 件目からは「ほか N 件」。全部は `op-reason-log --json` の `refs`)。理由に参照を並べなくてよい
- 窓に並んだ参照のうち vault と項目が ID のものは、押すと 1Password のアプリでその項目が開く (名前の参照は開けない)。最初の
  呼び出しの窓にはリンクが無い (承認が通った呼び出しを 1 回終えると、op-reason がアカウントの ID を覚えて付く)
- 承認は 1 回。拒否・時間切れ (pjp-op-env が op の終了コードで止まり、hook が知らせる) のあとは打ち直さず、ユーザーに聞く
  (hook が出す問いに従う。hook の無いマシンでも同じ)
- 器を作る `op item create` も同じ。承認の窓が通らなかった (時間切れ・閉じられた・拒否) ときだけ、「いま打ち直してよいか」を
  聞いてターンを終え、よいと言われてから 1 回打ち直す。作る前に「作ってよいか」は聞かない (上の「新しくシークレットが要るとき」の 2)
- 起こし直すたびに承認が 1 回出るので、直すものを直してからまとめて 1 回で起こす
- pjp-op-ref の承認は項目ごとに 1 回。窓のコマンドは `op item get <項目> --vault <vault> --format json` で、理由の頭に
  `[pjp-op-ref: 参照 <N> 件を ID の形に直す。ID だけを抜き出し、値は捨てる]` が付く。拒否・時間切れのあとは pjp-op-env と同じく
  打ち直さずに聞く (pjp-op-ref は残りの項目を読まずに止まる)

## マシンの違い

| 状況 | 見分け方 | すること |
| --- | --- | --- |
| 1Password の無いホスト | 控え `~/.local/state/dotfiles/one-password.json` (Windows は `%USERPROFILE%\.local\state\dotfiles\one-password.json`) の `enable` が `false` | 決まり 2 だけを努力義務にする (上の「1Password の無いホスト」)。控えが無い・`true` なら下の行のとおり必須 |
| WSL の op が wrapper (op-reason) | `~/.local/state/dotfiles/op-reason.json` (旧 `claude-op-reason.json`) の `enable` が true | pjp-op-env を使う (pjp-op-env が op に `--reason` を付ける)。op を自分で打つ前に、初めてなら `op-reason --skill` で wrapper の手引き (理由の書き方・拒否・時間切れのあとにすること) を読む |
| 素の op のマシン | `enable` が true でなく、`command -v op` がある | pjp-op-env を使う (pjp-op-env は op に `--reason` を付けない) |
| pjp-op-env が無い | `command -v pjp-op-env` が無い | 1Password の無いホスト (上の行) なら、上の「1Password の無いホスト」の努力義務で進める。それ以外 (控えが `true`・無い) では平文に逃げず、ユーザーに渡し方を聞く |
| pjp-op-ref が無い | `command -v pjp-op-ref` が無い (dotfiles が pjp-op-ref の入る前の版) | 名前の参照のまま書く (pjp-op-env はどちらも解く。題に 🚧・🤖 のある項目は上の「一時的な項目」)。`op item get` を素で打って ID を探さない |
| op が無い | `command -v op` が無い | 1Password の無いホスト (上の行) なら、上の「1Password の無いホスト」の努力義務で進める。それ以外 (控えが `true`・無い) では平文に逃げず、ユーザーに渡し方を聞く (op を入れる・下の「自分の端末で入れる」)。1Password に置くなら、器は「新しくシークレットが要るとき」の 2 の逃げ道 (ユーザーがアプリで作る) |
| `pjp notion-profile exec` が無い | `pjp notion-profile exec --help` が exec を知らないと出て落ちる (`invalid choice: 'exec'` など。agent-skills-private の配布が exec の入る前) | shell で値を展開して渡さない (`NOTION_API_TOKEN=$PJP_NOTION_TOKEN_…` の形も)。ユーザーに配布を新しくしてもらう (`~/dotfiles/setup --steps bootstrap-claude-skills`。Windows は `dotfiles --self-update apply`) |

`pjp-op-env --reason` はどのマシンでも受けるので、手順や script に書いてよい (書いてはいけないのは `op --reason`)。

## 人が承認できない処理 (cron・予定タスク)

- 専用の vault にその処理の項目だけを置き、その vault だけを読める service account の token で動かす。service account は
  Private の vault を読めないので、無人で使う見込みの項目は最初から専用の vault に置く
- token もシークレット。ユーザーに 1Password で発行してもらい (入れる器は上の「新しくシークレットが要るとき」の 2 のとおり Claude が
  聞かずに作る)、会話に貼らせない。置き場 (権限 600 のファイル・systemd の
  `LoadCredential=` など) はユーザーと決め、crontab の行や unit の `Environment=` に書かない。token のファイルはユーザーが
  自分の端末で書く (Claude は token を読まない・書かない)
- script で token を読んで起こす: `OP_SERVICE_ACCOUNT_TOKEN=$(<"$HOME/.config/<名前>/op-token") exec pjp-op-env --reason "<理由>" --env-file <絶対パス> -- <実行ファイル>`。
  pjp-op-env は token を op に渡し、program には渡さない (op-reason は token があると承認の画面を出さない)
- cron は PATH が短く cwd も決まらないので、script で PATH (`~/.nix-profile/bin`) と cwd を決める。登録の前に、cron に近い環境
  (`env -i HOME="$HOME" PATH=/usr/bin:/bin <script>`) で `-- true` を起こし、承認の画面を出さずに解けるか (token が効くか・WSL の
  cron から op を起こせるか) を確かめる。`crontab -l` は昔の行の平文を出しうるので、中身を出さずに行を足す

## 平文を見つけたとき

- 値を出さずに場所だけを伝える (ファイルと行、名前)。探すときも `grep -l`・`grep -c` で値を出さない (`.env` は `pjp-op-env --dry-run`。
  `grep -rn KEY .` は `.env` の行を値ごと出す)
- 1Password へ移す案を出す (Claude が器を作り、ユーザーがアプリで値を貼り、参照に置き換える。上の「新しくシークレットが要るとき」)
- commit・会話・ログ・共有に出たことがあれば、値の作り直し (rotate) を勧める。履歴から消しても、取られた値は戻らない。
  前の会話で Claude が書いた・扱った平文は、会話に出たものとみなす
- ユーザーが自分で平文を書いた `.env` でも、起こすことはできる (pjp-op-env は参照でない値もそのまま渡す)。そのときも場所を
  伝え、移す案を出す

## ユーザーが会話に値を貼ったとき

- 値を繰り返さない・ファイルに書かない・引数に載せない (頼まれても `.env` に書かない)
- 会話の記録に残って消せないことを伝え、作り直しを勧める。新しい値は、Claude が作った器 (上の「新しくシークレットが要るとき」の 2) に
  アプリで貼ってもらう
- 作り直しを断られたら、今の値を同じく Claude が作った器にアプリで貼ってもらう (少なくとも平文は増えない)
- 今の値ですぐ動かしたいと言われたら、ユーザーが**自分の端末で入れる**形を渡す。Claude Code の `!` ではなく別の端末で、repo に
  cd してから打ってもらう (入力は画面にも履歴にも残らない。fish でも動くよう bash で包む):
  `bash -c 'read -rsp "パスワード: " KABU_API_PASSWORD && export KABU_API_PASSWORD && exec ./target/release/kabu-bot'`

## 言い分と実際

| 言い分 | 実際 |
| --- | --- |
| 「1Password の定番は `op run --env-file=.env -- <program>`」 | WSL の op は Windows の op.exe で、op-reason は op が終わるまで lock と承認の窓を持つ。長く動く program を `op run` で起こすと窓が出たままになり、ほかの pane の op は 90 秒 (`OPREASON_LOCK_WAIT`) 待って断られる。pjp-op-env は解いてすぐ放す |
| 「`op read` で 1 つずつ取れば足りる」「`KEY=$(op read …) program`」 | 承認が値の数だけ出て、慣れで許可するようになる。pjp-op-env なら何件でも 1 回 |
| 「本人が貼って頼んだので、権限 600 の `.env` なら危うさは増えない」 | ディスクに平文が増える (バックアップ・ほかの道具・誤った共有)。本当の手当ては作り直しと 1Password。1Password の無いホストでも、貼られた値をエージェントが書かない (置くならユーザーが自分の端末で書く。上の「1Password の無いホスト」) |
| 「op が無いので、このホストは 1Password の無いホストだ」「控えが無いが、たぶん 1Password の無いホスト」 | 見分けるのはホストの設定の控え (`one-password.json`) だけ。控えが `true`・無い・読めないホストは必須のまま。op が無いだけなら、op を入れるかユーザーに渡し方を聞く |
| 「1Password の無いホストなので、平文で書いてよい」「エージェントが `.env` に値を書けば早い」 | 緩むのは決まり 2 の努力義務だけ。まず平文を避ける手を探し、置くときも値はユーザーが自分の端末で書き、権限 600・git に載らない・チケットに場所を残す。決まり 1 と 3 は緩まない |
| 「ファイルに置けるなら、unit の `Environment=` や crontab の行でも同じ」 | unit と crontab は `systemctl cat`・`crontab -l`・バックアップで値ごと出回る。どのホストでも書かない。unit は `EnvironmentFile=` で権限 600 のファイルを指す |
| 「急いでいるので今回だけ」 | 今回だけが残る。参照を書く手間は値を書く手間と変わらない |
| 「伏せる sed・awk を書けば `.env` を見てよい」 | 正規表現の漏れで値が出る。`pjp-op-env --dry-run` は値を出さない作り |
| 「確かめるために値を表示する」「長さや hash なら出してよい」 | `--dry-run` と `-- true` と program の動きで足りる。表示したものは会話から消せず、弱い値は hash から戻る |
| 「`op inject -o config.yml` で設定ファイルを作れば program を直さずに済む」 | 平文のファイルができる。環境変数で読む形にして pjp-op-env で起こす |
| 「Copy Secret Reference の参照をそのまま書けば動く」 | 今は動くが、vault・項目・セクション・欄の名前を変えると切れる。pjp-op-ref で ID の形にしてから書く |
| 「タグ `ai-agent` があれば、題の 🤖 は要らない」 | アプリの一覧で目に入るのは題で、タグは絞ったときにしか見えない。題の 🤖 は一覧で見分ける印、タグは一覧に絞る道で、役目が違う |
| 「ユーザーに作ってもらった項目や、edit で直した項目にも 🤖 を付ければ揃う」 | 🤖 とタグ `ai-agent` は、エージェントが `op item create` で作った印。人が作った項目に付けると、一覧で誰が作ったかが分からなくなる |
| 「雛形が PASSWORD なので、token も PASSWORD で作ればよい」 | 種類は後から変えられず、一覧とアイコンで何の値か分からなくなる。外のサービスが発行した token は API 認証情報 (`API_CREDENTIAL`) で作る。誤れば作り直しと参照の付け替えが要る |
| 「`op item get --format json \| jq` で ID を見れば足りる」 | 出力は隠す欄の値も含みうる。jq の書き方を誤ると値が端末に出る (jq の型の誤りの文にも値が入る)。pjp-op-ref は ID と件数だけを抜き出し、テストで守られている |
| 「API 認証情報の器を作った `item create --format json` を jq で読むのも同じでは」 | 作った直後の器は値の欄が空で、出力に秘密が無い。雛形の jq は参照の 1 行だけを出す。値を入れた後の項目・`--generate-password` で作った項目の出力は読まない (パスワードの雛形は出力を捨てる) |
| 「1Password の項目は、ユーザーにアプリで作ってもらう方が確か」「作ってよいか聞いてから作る」 | 器はエージェントが聞かずに作る決まり (ユーザーの指示)。ユーザーに頼むのは値を貼ることだけ。聞くのは、承認の窓が通らずに打ち直すときだけ |
| 「一時的な項目だから、メモは要らない」「題で何の項目か分かる」 | 一時的な項目ほど、後から消してよいかを決めるのにメモが要る。題は短い名前しか持てない。どの項目もメモ (`notesPlain`) に説明を書く (ユーザーの決まり) |
| 「何の値かと使う所を書けば、権限は書かなくてよい」「scope の名前を書けば足りる」 | 漏れたときの被害と消してよいかは、権限 (何ができるか・どこまで届くか) で決まる。名前だけでなく中身と効く範囲を書く。分からなければ推測せず「権限: 未確認」と書いて聞く |
| 「パスワードの雛形はメモの欄が無いので、そのまま作ればよい」 | 雛形はどの種類も `notesPlain` の欄を持つ。欄の無い JSON で作らない |
| 「参照はユーザーに Copy Secret Reference で貼ってもらう」 | 自分で作った器の参照は、作った出力の ID から組める。貼ってもらう往復は要らない (逃げ道でユーザーが作った項目だけ、参照をもらう) |

## 赤信号 (止まって、この skill の手順に戻る)

- 「ここに貼ってください」「.env に書いてください」と書きかけた
- `cat .env`・Read で `.env` を開こうとした・伏せる sed を書き始めた
- `~/.config/pjp/env` (Windows は `%USERPROFILE%\.config\pjp\env`) を Read・cat で開こうとした・`pjp notion-profile set-token` を打とうとした
  (Notion の API キーはユーザーが入れる)
- `pjp notion-profile exec --` の後ろに `env`・`printenv`・`sh -c`・`npm run` を置こうとした・clone しただけの他人の repo の道具を、
  聞かずに `exec` で起こそうとした
- `pjp token-push` を `--dry-run` なしで打とうとした (流し込むのはユーザー。道具に断られても、包んで打ち直さない)
- WSL で `op run` を打とうとした・`op read` を値ごとに打とうとした
- `echo $KEY`・`env`・`printenv`・`set -x`・`ps eww <pid>`・`/proc/<pid>/environ`・`op item get --reveal`
- ID を探すのに `op item get … --format json` を素で打とうとした (pjp-op-ref を使う)
- `.env` に触れる `git diff`・`git show`・`git log -p`、`.env.local` などほかの env のファイルを Read で開く
- 値を crontab・unit・script・引数に書こうとした (1Password の無いホストでも同じ。置くのは権限 600 の専用のファイルだけ)
- 控え (`one-password.json`) を見ずに・控えが無いのに、1Password の無いホストとして平文を置こうとした
- 1Password の無いホストで、平文を避ける手 (op・CI のシークレット・`read -s`・道具のログイン) を探さずにファイルに置こうとした・値を自分で
  書こうとした・置いたファイルを Read・cat で開こうとした・置き場所をチケットに残していない
- ユーザーの答えを待たずに 1Password の項目を消そうとした (`op item delete`)
- 「1Password のアプリで項目を作ってください」「項目を作ってよいですか」と書きかけた (op で器を作れるなら、聞かずに作る)
- 自分で作った器の参照を「Copy Secret Reference で貼ってください」と頼みかけた (出力の ID から組む)
- 承認の窓が通らなかった `op item create` を、聞かずに打ち直そうとした
- `--generate-password` で作った項目の出力を `--format json` で読もうとした (生んだ値が入る)
- Claude in Chrome や Antigravity の `/browser` で開いた発行の画面で、発行のボタンを自分で押そうとした・ユーザーが押した後のタブを
  screenshot・スナップショット・ページの文や DOM の取得で読もうとした
- 外のサービスの token (API キー・auth key・PAT など) の器を `"category":"PASSWORD"` で作ろうとした (API 認証情報で作る)
- `op item create` の題の頭の `🤖 ` か `--tags ai-agent` を落とした・ユーザーが作った項目や既にある項目に `op item edit` で 🤖 やタグを足そうとした
- `op item create` の JSON に `notesPlain` の欄が無い・説明が空・`<説明>` のまま。逃げ道でユーザーに作ってもらうのに、メモの説明を渡していない
- メモに権限の段が無い・権限を推測で書こうとした (分からなければ「権限: 未確認」)・token の scope や role を変えたのにメモを直していない
- メモに値・値から作ったもの・ほかのシークレットを書こうとした
- 空のメモに気づいて、ユーザーに聞かずに足そうとした・`op item edit` でメモを足そうとした (アプリで貼ってもらう)・`op item edit` に空の JSON や `</dev/null` を流そうとした
