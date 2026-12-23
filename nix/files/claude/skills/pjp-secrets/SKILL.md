---
name: pjp-secrets
description: >-
  <!-- @host: onePassword -->
  シークレット (API キー・パスワード・token・秘密鍵) を扱うときに読む。値が要る program を起こす・試すとき、.env・設定ファイル・CI・cron・
  systemd に認証情報を書くとき、.env の中身を確かめたくなったとき、ユーザーに値を設定・入力してもらいたくなったとき、外のサービスで key・token を
  発行してもらうとき、ユーザーが会話に値を貼ったとき、平文のシークレットを見つけたとき、op (1Password CLI) を打とうとしたとき、1Password の
  項目を作る (ユーザーに作ってもらいたくなったときも。器はエージェントが聞かずに作る)・一覧する・直す・消すとき、参照 (op://…) をもらった・ID の形に直すとき、token の
  権限 (scope・role) を変えたときに使う
  <!-- @else -->
  シークレット (API キー・パスワード・token・秘密鍵) を扱うときに読む。値が要る program を起こす・試すとき、
  .env・設定ファイル・CI・cron・systemd に認証情報を書くとき、ユーザーに値を入れてもらいたくなったとき、ユーザーが会話に
  値を貼ったとき、.env の中身を確かめたくなったとき、平文のシークレットを repo・ファイル・ログで見つけたときに使う
  <!-- @end -->
---

<!-- @host: onePassword -->
# pjp-secrets

シークレットの値は 1Password にだけ置き、会話・ファイル・端末に出さない。`.env` には `op://vault/項目/欄` の参照だけを書き、
program は `pjp-op-env` が起動のときに 1 回の op で値を解いて環境変数で渡す。

**決まりの字面を外れることは、決まりの意図を外れること。** 「本人が頼んだから」「今回だけ」「伏せれば見てよい」で崩さない。

## 3 つの決まり

1. **値を会話に貼らせない。** 「ここに貼って」「.env に書いて」と頼まない。参照 (`op://…`) だけをもらう
2. **値をファイルに平文で書かない。** `.env`・設定・script・crontab・systemd の unit・commit・チケット・cc-page のどれにも
3. **値を端末に出さない。** `op read` の素の出力・`cat .env`・Read で `.env` を開く・`env`・`printenv`・`echo $KEY`・`set -x` を打たない。
   値から作ったもの (長さ・hash・一致の比較) も出さない。値を `KEY=値 command` や引数に書かず、`pjp-op-env … --`・
   `pjp notion-profile exec … --` の後ろは実行ファイルとその引数だけにする (`sh -c` で値を展開しない)

## 場面と読む所

する前に、当たる行のファイルを読む (ファイルは `references/`。Windows の PowerShell で op を打つなら、`windows.md` も)。

| 場面 | 読むもの (中の見出し) |
| --- | --- |
| 新しい値が要る・ユーザーに 1Password に値を置いてもらう・`op item create` を打つ・メモを書く・一時的な項目を片付ける | `new-item.md` (新しくシークレットが要るとき・項目の種類の選び方・項目のメモ・一時的な項目・エージェントが作る項目) |
| 外のサービスの web の画面で key・token を発行してもらう | `issue-in-browser.md` (器を作るのと一緒に、発行の直前まで開くかを聞く) |
| `.env` に参照を書く・program を起こす・値を読む program を書く・CI や systemd に渡す・cron や予定タスクで動かす・もらった参照や `.env` の名前の参照を ID の形に直す | `run-with-env.md` (`.env` に参照を足して起こす・既にある `.env` の名前の参照を ID に直す・program の書き方・人が承認できない処理) |
| 既にある項目の欄を直す・種類を誤った・メモが空か権限が書かれていないと気づいた・token の権限や期限を変えた・項目を消す | `edit-item.md` (既にある項目の欄を書き換える・既にある項目のメモ) |

項目を作るときの決まり (細部は `new-item.md`): 器は Claude が聞かずに op で作り、ユーザーには値を貼ることだけを頼む。種類によらず・一時的でも、
メモ (`notesPlain`) に説明と**権限 (その値で何ができるか・どこまで届くか)** を必ず書く。

## 例外: ローカルに値を置くもの

ユーザーの決定で、次の 2 つはローカルに値を置く (ほかのシークレットは上の決まりのまま)。

| 値 | 置き場所 (Windows は `%USERPROFILE%` から同じ相対パス) | ユーザーが自分の端末で入れるコマンド | 有る無し・権限・日数だけを見る |
| --- | --- | --- | --- |
| Claude Code の token | `~/.config/claude-accounts/<名前>.env` の `CLAUDE_CODE_OAUTH_TOKEN` (Linux は権限 600 の平文、Windows は DPAPI の暗号文。`op://…` の参照も置ける。素の claude は名前 `default` で、宣言 `dotfiles.claude.tokens.default` のあるホストだけ) | `claude-account set-token <名前>` | `claude-account check <名前>`・`claude-account audit` |
| Notion の API キー | `~/.config/pjp/env` (`$XDG_CONFIG_HOME` があればその下) の `PJP_NOTION_TOKEN_<名前>` (大文字にし、`-` は `_`) | `pjp notion-profile set-token <名前>` | 棚卸しの skill・setup の知らせ (Windows は runner の notion-tokens)。有る無しは `pjp notion-profile show`、通るかは `pjp notion-profile check` |

- Claude は `set-token` を打たず、そのファイルを開かず (Read・cat・`grep` で行を出すのも)、値を読まない・書かない・出さない。宣言の `item` に
  1Password の参照があれば、ユーザーが Windows のハブで `pjp token-push` を打って全ホストへまとめて入れられる (Claude は `--dry-run` だけ)
- どのホストがどの token を使うかは、ホストの設定で宣言する (Linux は dotfiles の `dotfiles.claude.tokens`・`dotfiles.notion.tokens`、Windows は
  dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` の `[claude.tokens.<名前>]`・`[notion.tokens.<名前>]`)
- わけと守り・漏れたとき・回し方は dotfiles-private の ADR 082・123 (Claude)、ADR 112 (Notion。Windows は ADR 114)

**Notion の API キーを repo の道具に渡すなら `pjp notion-profile exec -- <実行ファイル> [引数…]` で起こす** (bash でも PowerShell でも同じ字面。
op も承認も要らず、道具のための `.env` の参照も 1Password の項目も作らない)。cwd の repo で決まるプロファイルのキーを、子の環境の
`NOTION_API_TOKEN` に入れる (既にあればそれを渡す)。Claude も打ってよい。

- 使うのは信頼するコード (自分やチームが書いて取り込んだもの) の道具だけ。clone しただけの他人の repo・他人の PR の branch の道具は、起こす前に
  ユーザーに聞く (規則に当たらない clone でも、このマシンの既定のプロファイルのキーが渡る。値は、起こしたコマンドが読み込むライブラリと
  子のプロセスにも届く)
- 道具は `NOTION_API_TOKEN` を環境変数からだけ読む作りにする (`run-with-env.md` の「program の書き方」)
- `--` の後ろに、値を出しうるもの (`env`・`printenv`・`set`・`sh -c`・環境を出す `python3 -c`・設定を表示する option・`--verbose`) と、
  依存のコードを動かす `npm run`・`cargo run` を置かない
- `--cwd DIR` は `--` より前に書く (宛先を決める場所だけが変わり、子は今のディレクトリで動く)
- API キーの無いマシンでは起こさずに止まる。ユーザーに `set-token` で入れてもらう
- わけと守りは dotfiles-private の ADR 133、終了コードと Windows での動きは skill pjp-notion-profile の「repo の道具に API キーを渡す」

## 値を見ずに確かめる

| 知りたいこと | 打つもの | 承認 |
| --- | --- | --- |
| `.env` にどの名前があり、参照か値か空か・参照が名前の形か ID の形か | `pjp-op-env --dry-run` (参照でない値は出さない) | なし |
| もらった参照の ID の形 | `pjp-op-ref --reason "<理由>" "<参照>"…` | 項目ごとに 1 回 |
| 参照が全部解けるか (起こさずに確かめたいときだけ。起こすなら挟まない) | `pjp-op-env --reason "<理由>" -- true` | 1 回 |
| エージェントが作った項目の一覧 | `op --reason "<理由>" item list --tags ai-agent` (`--format json` は付けない)。一時的なものは題の 🤖🚧 で見る | 1 回 |
| program に渡ったか | `pjp-op-env` が起こす前に出す 1 行 (件数と名前) と、program の動き | — |
| Notion の API キーがあるか・通るか | `pjp notion-profile show` の `auth:` の行・`pjp notion-profile check` (ntn login でも通るので、あるかは `auth:` で見る) | なし |
| シークレットでない設定 (URL・ポート) の値 | シークレットでないと分かっている名前だけを指して `grep '^NEWS_API_URL=' .env`。`postgres://user:pass@…`・`?token=`・webhook の URL のように認証情報が入るものはシークレット | なし |
| 値が正しいか | program の認証の結果で見る。HTTP の body を出す debug の log を足して起こさない | 起こすたびに 1 回 |

`--dry-run` が「読めない行」で止まったら、ファイル名と行番号だけをユーザーに伝えて直してもらう (行の中身を見ない)。

## 理由と承認

- 理由は、何のために何を読むかを 1 文で書く: `--reason "ニュースの bot を起こすのにニュースの API のパスワードを読む"`。読む参照は承認の窓に
  並ぶので書かなくてよい
- **拒否・時間切れのあとは打ち直さず、ユーザーに聞く** (hook が出す問いに従う。hook の無いマシンでも同じ)。`op item create` も、窓が通らなかった
  ときだけ「いま打ち直してよいか」を聞いてターンを終え、よいと言われてから 1 回打ち直す
- 承認は、`pjp-op-env` が起こすたびに 1 回、`pjp-op-ref` が項目ごとに 1 回。直すものを直してからまとめて 1 回で起こす。`op read` で値を
  取り出さない (`KEY=$(op read …) program` の形も、値が 1 つでも。承認が増え、慣れで許可するようになる)
- pjp-op-ref の承認の窓には `op item get <項目> --vault <vault> --format json` と出る (道具が ID だけを抜き出し、値は捨てる)
- op・pjp-op-env・pjp-op-ref を打つ Bash の timeout は、どれも 600000 にする (承認を待つ間に止められないように)

## マシンの違い

| 状況 | 見分け方 | すること |
| --- | --- | --- |
| WSL の op が wrapper (op-reason) | `~/.local/state/dotfiles/op-reason.json` の `enable` が true | 手順のとおり打つ。op を自分で打つ前に、初めてなら `op-reason --skill` で手引きを読む |
| Windows (WSL でない) | `Get-Command op-reason` がある | 手順の `op --reason …` を `op-reason --reason …` と打つ (素の `op`・`op.exe` は打たない)。PowerShell の形は `references/windows.md`。pjp-op-env・pjp-op-ref は無い (下の行) |
| 素の op のマシン | `enable` が true でなく、`command -v op` がある | 自分で打つ `op` から `--reason` を外す (pjp-op-env・pjp-op-ref の `--reason` はどのマシンでも受ける) |
| pjp-op-env が無い | `command -v pjp-op-env` が無い | 平文に逃げず、ユーザーに渡し方を聞く |
| pjp-op-ref が無い | `command -v pjp-op-ref` が無い | 名前の参照のまま書く (pjp-op-env はどちらも解く)。題に 🤖・🚧 のある項目は名前では解けないので、API 認証情報の器は雛形が出した ID の参照を使い、出力を捨てた項目だけユーザーに Copy Secret Reference で参照をもらう。`op item get` を素で打って ID を探さない |
| op が無い | `command -v op` が無い | 平文に逃げず、ユーザーに渡し方を聞く (op を入れる・下の「自分の端末で入れる」)。1Password に置くなら、器はユーザーがアプリで作る (`new-item.md` の「逃げ道」) |
| `pjp notion-profile exec` が無い | `pjp notion-profile exec --help` が、exec を知らないと出て落ちる (`invalid choice: 'exec'` など。初回の組み立ての失敗とは別) | shell で値を展開して渡さない (`NOTION_API_TOKEN=$PJP_NOTION_TOKEN_…` の形も)。ユーザーに配布を新しくしてもらう (`~/dotfiles/setup --steps bootstrap-claude-skills`。Windows は `dotfiles --self-update apply`) |

## 平文を見つけたとき

- 値を出さずに場所だけを伝える (ファイルと行、名前)。探すときも `grep -l`・`grep -c` で値を出さない (`.env` は `pjp-op-env --dry-run`。
  `grep -rn KEY .` は `.env` の行を値ごと出す)
- 1Password へ移す案を出す (`new-item.md` のとおり Claude が器を作り、ユーザーがアプリで値を貼り、参照に置き換える)
- commit・会話・ログ・共有に出たことがあれば、値の作り直し (rotate) を勧める。履歴から消しても、取られた値は戻らない。
  前の会話で Claude が書いた・扱った平文は、会話に出たものとみなす
- ユーザーが自分で平文を書いた `.env` でも、起こすことはできる (pjp-op-env は参照でない値もそのまま渡す)。そのときも場所を伝え、移す案を出す

## ユーザーが会話に値を貼ったとき

- 値を繰り返さない・ファイルに書かない・引数に載せない (頼まれても `.env` に書かない)
- 会話の記録に残って消せないことを伝え、作り直しを勧める。新しい値は、Claude が作った器 (`new-item.md`) にアプリで貼ってもらう
- 作り直しを断られたら、今の値を同じく Claude が作った器に貼ってもらう (少なくとも平文は増えない)
- 今の値ですぐ動かしたいと言われたら、ユーザーが**自分の端末で入れる**形を渡す。Claude Code の `!` ではなく別の端末で、repo に
  cd してから打ってもらう (入力は画面にも履歴にも残らない。fish でも動くよう bash で包む):
  `bash -c 'read -rsp "パスワード: " NEWS_API_PASSWORD && export NEWS_API_PASSWORD && exec ./target/release/news-bot'`

## 言い分と実際

| 言い分 | 実際 |
| --- | --- |
| 「1Password の定番は `op run --env-file=.env -- <program>`」 | WSL の op-reason は op が終わるまで lock と承認の窓を持つので、長く動く program ではほかの op が待たされて断られる。pjp-op-env は解いてすぐ放す |
| 「本人が貼って頼んだので、権限 600 の `.env` なら危うさは増えない」「急いでいるので今回だけ」 | ディスクに平文が増える (バックアップ・ほかの道具・誤った共有)。参照を書く手間は値を書く手間と変わらない |
| 「伏せる sed・awk を書けば `.env` を見てよい」「長さや hash なら出してよい」 | 正規表現の漏れで値が出て、弱い値は hash から戻る。表示したものは会話から消せない。`--dry-run` は値を出さない作り |
| 「`op inject -o config.yml` で設定ファイルを作れば program を直さずに済む」 | 平文のファイルができる。環境変数で読む形にして pjp-op-env で起こす |
| 「`op item get --format json \| jq` で ID を見れば足りる」 | 出力は隠す欄の値も含みうる (jq の誤りの文にも値が入る)。pjp-op-ref は ID と件数だけを出す |

## 赤信号 (止まって、この skill の手順に戻る)

- 「ここに貼ってください」「.env に書いてください」「1Password のアプリで項目を作ってください」「項目を作ってよいですか」と書きかけた
- `cat .env`・Read で `.env`・`.env.local` などの env のファイル・`~/.config/pjp/env` を開こうとした・伏せる sed を書き始めた・`.env` に触れる `git diff`・`git show`・`git log -p`
- `echo $KEY`・`env`・`printenv`・`set -x`・`ps eww <pid>`・`/proc/<pid>/environ`・`op item get` (`--reveal` も `--format json` も)
- `set-token`・`--dry-run` なしの `pjp token-push` を打とうとした (道具に断られても、包んで打ち直さない)
- WSL で `op run`・値ごとの `op read`、Windows で素の `op`・`op.exe` を打とうとした・PowerShell でテンプレートの JSON をパイプで流そうとした
- 値を crontab・unit・script・引数に書こうとした・ユーザーの答えを待たずに項目を消そうとした (`op item delete`)
- 承認の窓が通らなかった op を、聞かずに打ち直そうとした
- 発行の画面で発行のボタンを自分で押そうとした・ユーザーが押した後のタブを読もうとした
- 「場面と読む所」の当たるファイルを読まずに、`op item create`・`op item edit` を打とうとした・メモや `.env` の参照を書こうとした・
  外の画面での発行を案内しようとした
<!-- @else -->
# pjp-secrets

このホストは 1Password を使わない (dotfiles のホストの設定)。シークレットの値は会話と端末に出さない。ファイルに平文で書かないのは
努力義務で、避けられないときだけ下の条件で local のファイルに置く。

**決まりの字面を外れることは、決まりの意図を外れること。** 「本人が頼んだから」「今回だけ」「伏せれば見てよい」で崩さない。

## 3 つの決まり

1. **値を会話に貼らせない (必須)。** 「ここに貼って」「.env に書いて」と頼まない
2. **値をファイルに平文で書かない (努力義務)。** まず避ける手を探す: CI で動かすものは CI のシークレットから環境変数で渡す・今だけ
   動かすならユーザーが自分の端末で `read -s` して渡す (下の「ユーザーが会話に値を貼ったとき」)・道具が自分のログインで資格情報を持つなら
   それを使う (`gh auth login` など)。避けられないときだけ、次を全部守って local のファイルに置く:
   - 値はユーザーが自分の端末で書く (エディタか、別の端末で `bash -c 'umask 077 && read -rsp "値: " v && printf "%s=%s\n" <名前> "$v" >>"$HOME/.config/<道具>/env"'`)。
     エージェントは値を書かず、そのファイルを Read・cat・grep で開かない。器 (空のファイル・権限・`.gitignore`) は用意してよい
   - 権限は 600 (`install -m 600 /dev/null <file>`。ディレクトリは 700)。Windows は `%USERPROFILE%` の下 (継いだ ACL で本人だけが読める)
   - git に載らない。repo の外 (`~/.config/<道具>/`) に置く。repo の中なら `git check-ignore -q <file>` で確かめる
   - 置き場所をチケットに残す (`pjp ticket note TKT-n "…" --detail "<パス>・<変数の名前>・<何の値か>"`。値は書かない)
   - commit・チケット・cc-page・ログ・crontab の行・systemd の unit の `Environment=` には書かない (unit は `EnvironmentFile=` で指す)
3. **値を端末に出さない (必須)。** `cat .env`・Read で `.env` を開く・`env`・`printenv`・`echo $KEY`・`set -x` を打たない。値から作ったもの
   (長さ・hash・一致の比較) も出さない。値を `KEY=値 command` や引数に書かない。program へは環境変数で渡し (program が自分でファイルを
   読むか、`set -a && . <file> && set +a && exec <実行ファイル>` の script で起こす)、値が正しいかは program の認証の結果で見る

## 例外: Claude Code の token・Notion の API キー

ユーザーの決定でローカルに値を置く (Claude Code の token は `~/.config/claude-accounts/<名前>.env` の `CLAUDE_CODE_OAUTH_TOKEN`、Notion の
API キーは `~/.config/pjp/env` の `PJP_NOTION_TOKEN_<名前>`。Windows は `%USERPROFILE%` から同じ相対パス)。値はユーザーが
`claude-account set-token <名前>`・`pjp notion-profile set-token <名前>` で入れる。エージェントは `set-token` を打たず (`pjp token-push` は
`--dry-run` だけ)、そのファイルを開かず、値を読まない・書かない・出さない。確かめるのは `claude-account check <名前>`・
`pjp notion-profile show`・`pjp notion-profile check` で、有る無しと権限と日数だけ。repo の道具に Notion の API キーを渡すなら
`pjp notion-profile exec -- <実行ファイル> [<引数>…]` で起こす (`--` の後ろに `env`・`sh -c`・`npm run` を置かない。clone しただけの
他人の repo の道具は聞いてから)。わけは dotfiles-private の ADR 082・112・133 (Windows は ADR 114)。

## 平文を見つけたとき

- 値を出さずに場所だけを伝える (ファイルと行、名前)。探すときも `grep -l`・`grep -c` で値を出さない
- commit・会話・ログ・共有に出たことがあれば、値の作り直し (rotate) を勧める。履歴から消しても、取られた値は戻らない
- 権限が 600 でない・git に載るなら、上の決まり 2 の置き方に移す案を出す

## ユーザーが会話に値を貼ったとき

- 値を繰り返さない・ファイルに書かない・引数に載せない (頼まれても書かない。置くならユーザーが自分の端末で書く)
- 会話の記録に残って消せないことを伝え、作り直しを勧める
- 今の値ですぐ動かしたいと言われたら、ユーザーが自分の端末で入れる形を渡す (別の端末で repo に cd してから。入力は画面にも履歴にも残らない):
  `bash -c 'read -rsp "パスワード: " NEWS_API_PASSWORD && export NEWS_API_PASSWORD && exec ./target/release/news-bot'`

## 赤信号 (止まって、この skill の決まりに戻る)

- 「ここに貼ってください」「.env に書いてください」と書きかけた・値を自分でファイルに書こうとした
- `cat .env`・Read で `.env`・置いた値のファイル・`~/.config/pjp/env` を開こうとした・伏せる sed を書き始めた
- 平文を避ける手を探さずにファイルに置こうとした・置き場所をチケットに残していない
- 値を crontab の行・unit の `Environment=`・script・引数に書こうとした
- `echo $KEY`・`env`・`printenv`・`set -x`・`ps eww <pid>`・`/proc/<pid>/environ`
<!-- @end -->
