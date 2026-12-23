<!-- @host: onePassword -->
# 新しく 1Password の項目を作る

外のサービスの key・token を置いてもらう、パスワードを生む、一時的な値を置くときの手順。値を外のサービスの画面で発行してもらうなら
`issue-in-browser.md` も読む。`.env` への書き方と起こし方は `run-with-env.md`、PowerShell で打つなら `windows.md`。

## 新しくシークレットが要るとき

repo の道具に Notion の API キーを渡すだけなら、項目も `.env` の参照も作らない (program を `NOTION_API_TOKEN` を読む作りにし、SKILL.md の
`pjp notion-profile exec` で起こす)。

1. program が読む環境変数の名前を決める (program は環境変数を読むだけで、op を呼ばない)
2. **項目 (器) は Claude が op で作る。作ってよいかをユーザーに聞かない** (ユーザーの決まり)。外のサービスが発行する値でも空の器は Claude が
   作り、ユーザーに頼むのは「アプリでその項目の欄に値を貼る」ことだけにする
   - 作る前に、vault・題・種類を 1 行で伝える (知らせるだけで、答えは待たない)。vault は同じ用途の参照が使っているもの、無人で動かす
     見込みがあれば専用の vault (`run-with-env.md` の「人が承認できない処理」)、手がかりが無ければ `Private`
   - 種類は下の「項目の種類の選び方」で選び、下の雛形の `<…>` を埋めて打つ。題の頭に `🤖 ` (一時的なら `🤖🚧 `)、タグ `ai-agent`、メモ
     (`notesPlain`) の説明を、どの種類でも必ず入れる
   - 打つと 1Password の承認の窓が出る。通らなかったときだけ、SKILL.md の「理由と承認」のとおり聞いてから 1 回打ち直す
3. 空の器 (API 認証情報など) なら、値を貼ってもらう (1Password の中で生んだパスワード・ログインには、もう値が入っているので頼まない)
   - 外のサービスの画面でこれから発行する値なら、先に `issue-in-browser.md` を読み、発行の案内 (発行の直前まで開くかを聞くなど) も添える
   - 「1Password のアプリで vault `<vault>` の項目 `🤖 <名前>` を開き、欄 `credential` に値を貼って保存してください」と頼み、貼ったと言われてから
     先へ進む (空の欄も op は解くので、`-- true` では入れたかは分からない)。参照を貼ってもらう往復は要らない
4. 参照を ID の形で手に入れ、`.env` に足して起こす (`run-with-env.md`)
   - API 認証情報: 雛形が出した `op://<vault の ID>/<項目の ID>/credential` をそのまま使う
   - パスワード・ログイン (出力を捨てる): `op://<vault>/🤖 <名前>/password` を pjp-op-ref に通す

## 項目の種類の選び方 (category)

**種類は作った後に変えられない** (アプリでも CLI でも)。中身で選ぶ。参照の最後の欄も種類で変わる。

| 中身 | 種類 | 値の欄 | 作り方 |
| --- | --- | --- | --- |
| 外のサービスが発行した API キー・token (Notion の API キー・`claude setup-token` の token・Tailscale の auth key・GitHub の PAT など) | `API_CREDENTIAL` (API 認証情報) | `credential` | 値を空で作り、ユーザーがアプリで貼る |
| Claude が生んでよいパスワード (ローカルの DB のパスワードなど) | `PASSWORD` (パスワード) | `password` | `--generate-password` で 1Password の中で生む |
| Web の画面にログインするのにも使うパスワード (機械の root で管理画面にも入るものなど) | `LOGIN` (ログイン) | `password` (ほかに `username` と website) | 同じく生む。ブラウザの拡張が website に合う画面へ組で自動入力するのはログインだけなので、`PASSWORD` で作らない |
| ほか (SSH 鍵・データベース・セキュアノートなど) | `op item template list` で中身に合うもの | `op item template get <種類>` で見る | 作る前に種類と欄をユーザーに伝える (許可は求めない)。テンプレートの `fields` にメモの欄を入れる (もう `notesPlain` があれば、その `value` に書く) |

外のサービスの token を `PASSWORD` で作らない (一覧とアイコンで何の値か分からなくなる)。種類を誤ったら `edit-item.md`。

### 雛形

API 認証情報 (出力から ID の参照を 1 行出す。作った直後の `credential` は空なので、値は出ない):

```sh
printf '%s' '{"title":"🤖 <名前>","category":"API_CREDENTIAL","fields":[{"id":"credential","type":"CONCEALED","label":"credential","value":""},{"id":"notesPlain","type":"STRING","purpose":"NOTES","label":"notesPlain","value":"<メモ>"}]}' | op --reason "<理由>" item create --vault "<vault>" --tags ai-agent --format json - | jq -r '"op://\(.vault.id)/\(.id)/credential"'
```

パスワード (`password` の欄は空で渡す。**出力には生んだ値が入るので、捨てる**。`--format json` で ID を抜かない):

```sh
printf '%s' '{"title":"🤖 <名前>","category":"PASSWORD","fields":[{"id":"password","type":"CONCEALED","purpose":"PASSWORD","label":"password","value":""},{"id":"notesPlain","type":"STRING","purpose":"NOTES","label":"notesPlain","value":"<メモ>"}]}' | op --reason "<理由>" item create --vault "<vault>" --tags ai-agent - --generate-password=letters,digits,32 >/dev/null
```

ログイン (website はログインの画面の URL を port も含めて書く。出力は捨てる):

```sh
printf '%s' '{"title":"🤖 <名前>","category":"LOGIN","fields":[{"id":"username","type":"STRING","purpose":"USERNAME","label":"username","value":"<ユーザー名>"},{"id":"password","type":"CONCEALED","purpose":"PASSWORD","label":"password","value":""},{"id":"notesPlain","type":"STRING","purpose":"NOTES","label":"notesPlain","value":"<メモ>"}],"urls":[{"label":"website","primary":true,"href":"<URL>"}]}' | op --reason "<理由>" item create --vault "<vault>" --tags ai-agent - --generate-password=letters,digits,32 >/dev/null
```

- ログインを作ったら、website の欄の右の「自動入力の動作」を「この正確なホストにのみ入力」(Only fill on this exact host) に切り替えて
  もらう (ユーザーの決まり。op では決められない)。値を貼ってもらう往復があればそこで一緒に、無ければ作った後に頼む
- `<メモ>` は下の「項目のメモ」の説明を 1 つの JSON の文字列にしたもの。全体が一重引用符の中なので `'` を入れない。`"` と `\` は `\"`・`\\`、
  改行は `\n`、節の間の空行は `\n\n`、子の項目の字下げは `\n` の後ろに空白 2 つ (`\n  - …`) と書く。`\t` は使わない
- テンプレートは stdin から読ませ、`-` を付ける。テンプレートを流さずに打つなら `</dev/null` を付ける (無いと、承認の窓の前で止まる)。素の op のマシンでは `--reason` を外す。jq が無ければ API 認証情報の出力も捨て、参照は
  pjp-op-ref で ID にする

### 逃げ道 (op を打てない・器を作れないときだけ)

op が無い・聞いて打ち直しても承認が通らない・作れる vault が無いときは、ユーザーに 1Password のアプリで項目を作って値を入れてもらう。

- 種類 (「API 認証情報」「パスワード」など) と、題 (人が作るので 🤖 は付けない。一時的なら `🚧 <名前>`) をそのまま写せる字面で伝える
- メモに入れる説明も Claude が書き、コードブロックで渡す。作ったと言われたら、メモも入れたかを確かめる
- 参照だけをもらう (アプリの欄のメニュー「Copy Secret Reference」)。pjp-op-ref に通して ID の形にする

## 項目のメモ (`notesPlain`。必ず書く)

種類によらず・一時的な項目でも・逃げ道でユーザーが作る項目でも、必ず説明を書く (ユーザーの決まり。題だけでは、何のためか・消してよいかが
後から分からない)。分かる節は全部書き、分からない節は節ごと省く。**【権限】の節は省かない。**

```text
【何の値か】
- <題の要約 (体言止め。例: OpenTofu の state を暗号化する passphrase)>
  - <1 文の詳細。外のサービスの token なら、発行した所 (サービスと画面の名前) も>

【権限】
- <権限の主語 (体言止め。token なら <サービス> の token の <scope の名前>、パスワードなら入れる先の DB の role やログインするユーザー)>
  - <できること 1 文>
  - <効く範囲・届くもの 1 文>
- 漏れたときの被害
  - <1 文>
- 権限の正本
  - <どこで決めたか 1 文>

【使う所】
- <使う場面 (体言止め)>
  - <repo>/<ファイル> の <環境変数の名前 (.env の名前)>

【作った時】
- <YYYY-MM-DD> (<チケットの ID や作業の名前>)
  - <何の作業で作ったか 1 文>

【消すと】
- <どうなるか (体言止め。例: state の読み出し不能)>
  - <1 文 (例: 消す前に作り直しが要る)>

【回し方】
- <体言止め (例: 管理画面での発行し直し)>
  - <手順 1 文>

【用が済んだら消す】
- <一時的な項目だけ。いつ・何が済んだら消すか (体言止め)>
  - <1 文>
```

- 形: 節の見出しは `【…】` の 1 行 (Markdown の `#` は使わない)、節の間は空行 1 つ。親の項目 (`- `) は体言止めの一言、子の項目 (空白 2 つの
  字下げ。tab は使わない) は 1 文 1 項目。「見出し: 長い文」の 1 行にしない。1Password はメモを Markdown として描くので、`*`・`_`・`` ` `` は
  名前に入るとき以外は使わない
- 【権限】に書くもの: 権限・scope・role の名前と、それで何ができるか・効く範囲 (どの資源の全体か一部か。例: 1 つの repo だけ)・できないこと
  (読むだけか、書ける・消せるか)・強い権限なら漏れたときに起こりうること (例: 実質管理者・全 repo に push できる)・権限の正本 (どの repo の
  どのファイル・どの管理画面の設定)・期限があれば期限
- 権限を持たない値 (暗号化の passphrase・署名の鍵など) は「これ自体は権限を持たない」と書き、復号・署名できるもの・ほかの値と合わせて何に
  届くかを書く
- 権限が分からなければ推測で書かず、`- 未確認` と書いてユーザーに確かめるかを聞く。分かったら `edit-item.md` の「既にある項目のメモ」のとおり直す
- 値そのもの・値から作ったもの (長さ・hash・頭の数文字)・ほかのシークレットは書かない

## エージェントが作る項目 (題の頭に 🤖・タグ ai-agent)

エージェント (Claude・Codex など) が `op item create` で作る項目は、題の頭に `🤖 ` (🤖 と半角の空白)、一時的なら `🤖🚧 ` (🤖 が先で、絵文字の間に
空白を入れない) を付け、`--tags ai-agent` を付ける (タグは JSON の欄でなく flag で渡す)。題の印はアプリの一覧で見分けるため、タグは絞って一覧する
ため (`op item list --tags ai-agent`・アプリの左の「タグ」) で、両方付ける。

- 付けるのは、エージェントが `op item create` で作るときだけ。ユーザーがアプリで作る項目 (頼んだものも) と、`op item edit` で触る既にある項目には
  付けない (一覧で誰が作ったかが分からなくなる)
- 名前の形の参照に使える字は、英数字・`-`・`_`・`.`・空白だけ。ほかの字 (🤖・🚧・日本語) のある題は、名前の形 (`op://<vault>/🤖 <名前>/<欄>`) では
  op で解けない。雛形の出力か pjp-op-ref で ID の参照にする (pjp-op-ref は
  題で引くので、印のある題のまま渡してよい)

## 一時的な項目 (題の頭に 🚧)

用が済んだら消す項目 (使い切りの key・作業の間だけ使う値・試しの値など) は、題の頭に `🚧 ` を付ける (例: `🤖🚧 deploy-token-staging`)。
program がずっと読む値 (常駐する bot の API キー・使い続ける DB のパスワードなど) には付けない。

- 用が済んだら、その項目と、`.env` などに書いた参照の行を消すかをユーザーに聞く。消すのは答えをもらってから。アプリで消してもらうか、ID で消す:
  `op --reason "<理由>" item delete <項目の ID> --vault <vault>` (ID と vault は参照の 2 つ目と 1 つ目の部分)
- ずっと使うことになったら、題から 🚧 だけを外してもらう (`🤖🚧 <名前>` は `🤖 <名前>` に。タグは残す)。ID の参照は題を変えても切れない
<!-- @end -->
