<!-- @host: onePassword -->
# 外のサービスの画面で発行してもらう

値を外のサービスの web の管理画面で発行してもらうとき (Tailscale の auth key・GitHub の PAT・各種の API キーなど) は、器を作る
(`new-item.md`) のと一緒に、発行の直前 (ボタン 1 つで発行できる所) までブラウザ操作で用意するかをユーザーに聞く・案内する (ユーザーの決まり。
器は聞かずに作り、聞くのはこちらだけ)。

## 共通の守り (どのエージェントでも)

- ログインはユーザーがする (ログイン画面・2 段階認証・CAPTCHA が出たら操作せず、止まってユーザーに頼む)
- 発行の欄 (説明・期限・権限・タグなど) を全部埋めて、**発行のボタンを押さずに止まる**
- 埋めた権限の欄 (scope・role・効く資源・期限) の中身は、器のメモの【権限】の節に写す (決まっていれば作るときに書き、後で決まったら
  `edit-item.md` の「既にある項目のメモ」のとおり貼ってもらう)。ユーザーが画面で権限を変えたら、変えた中身を聞いてメモを直す
- **ユーザーが発行のボタンを押した後は、そのタブを一切読まない** (screenshot・スナップショット・ページの文や DOM の取得・要素を探す操作など。
  発行された値が会話に写る)。値を器に貼ったと言われたら、画面を読まずにタブを閉じる (か、ユーザーに閉じてもらう)

<!-- @agent: claude -->
## 開き方

「Claude in Chrome で発行の直前まで開きましょうか」と聞く。よいと言われたら Claude in Chrome で管理画面を開き、上の守りで進める。hc のハブの
会話では、Claude in Chrome を使う子 (`--chrome`) を立てて任せる (立て方は skill `pjp-hc-child` の `references/chrome.md`)。
<!-- @elif-agent: agy -->
## 開き方

標準の `/browser` コマンド (`browser` subagent。同じマシンの Google Chrome に Chrome DevTools MCP でつなぐ) で進める。`/browser` はユーザー専用で
エージェントからは起動できないので、管理画面の URL・入力する項目・止まる所をまとめた、そのまま打てる 1 文を渡す:

`/browser <管理画面の URL> を開き、<説明・期限・権限・タグなど> を入力して、発行ボタンは押さずに止まってください。ログイン画面が出たらログインせずに止まってください`

- 前提: (1) 同じマシンで Google Chrome v144 以上が動いている (2) Chrome の `chrome://inspect/#remote-debugging` で「Allow remote debugging for
  this browser instance」が ON (3) `PATH` に Node.js (`npx`) がある (4) 初めてつなぐとき、Chrome の確認で 60 秒以内に「Allow」を押す
- ローカルの Chrome にしかつながらないので、hc のハブの会話でも子を立てず、ローカルのハブ自身がユーザーの打つ `/browser` で進める
  (エージェントごとの整理は skill `pjp-hc-child` の `references/chrome.md`)
<!-- @else -->
## 開き方

組み込みのブラウザ操作が無いので、下の手で進める。
<!-- @end -->

## 使えないとき

前提が整っていない (拡張がつながらない・Chrome が古い・remote debugging が OFF・リモートのマシンでローカルの Chrome が無い・skill の一覧に
`pjp-hc-child` が無いハブなど) か断られたら、管理画面の URL と手順 (メニューの名前・選ぶ値) を文で伝え、ユーザーに発行して器に貼ってもらう。
<!-- @else -->
# 外のサービスの画面で発行してもらう

このホストは 1Password を使わない (dotfiles のホストの設定)。
<!-- @end -->
