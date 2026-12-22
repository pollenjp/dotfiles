---
name: pjp-dotfiles-register-win-host
description: >-
  Windows の PC のホストの値を、手元の %USERPROFILE%\.config\dotfiles\host.toml から dotfiles-private の
  win/hosts/<Windows のユーザー名>@<PC の名前>.toml へ移す (登録する) とき・登録した Windows のホストの値を直すときに読む。
  新しい Windows の PC の手順の 5. (ホストの値を個人の設定にし、dotfiles-private に足す) をするとき、Windows で
  「この PC を dotfiles-private に登録して」「host.toml を dotfiles-private の管理に移して」「この PC の group を all にして」
  「この PC に道具 (windowsXxx) を足して」と言われたとき、dotfiles check が「ホストの値が 2 つある」と出したときにも読む。
  Nix の要らない手順だけで書いてあり、Windows の Claude Code・agy・Codex で使える。Linux・macOS・WSL の home-manager の
  ホスト (nix/hosts/*.nix) の登録は pjp-dotfiles-register-host の側。
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-register-win-host

Windows の runner が読むホストの値を、その PC だけにある手元の `%USERPROFILE%\.config\dotfiles\host.toml` から、private な
dotfiles-private の `win/hosts/<Windows のユーザー名>@<PC の名前>.toml` へ移す。書き方と書ける値は dotfiles の `win/README.md` の
「ホストの値」が正で、この skill は移し方・人と確かめること・PR と merge の後の手を持つ。

やることは 3 つ。

1. 手元の `host.toml` を `win/hosts/<名前>.toml` に写した下書きを作る
2. 中身を人と確かめる (group・道具の switch の足し引き・`[power]` などの値)。`dotfiles check --host-file` で検査する
3. dotfiles-private に PR を出す。merge の後、clone を進めてから手元の `host.toml` を退ける

ホストの要約のページ (dotfiles-private の `docs/hosts/`) は Nix で作るので、Windows では作らない。PR の CI (dotfiles-private の
workflow `host-summaries`) が出し直して、PR の branch に commit を足す (dotfiles-private の ADR 145)。Notion への写し (docs-notion の
sync) は、merge の後に Linux の AI が流す。Windows の AI で sync を流せるようにするのは別のチケットで足す。それまでは Windows の
AI は sync を流さず、PR の本文と報告に「merge の後に Linux の AI が sync を流す」と書く。

## 前提

- Windows の PowerShell 7 の会話。`dotfiles` (PowerShell の関数。runner を起こす)・`git`・`gh` が使える
- gh に pollenjp のアカウントでログインし、bootstrap を `-Private` で流してある (dotfiles-private の clone がある。既定の置き場は
  `%USERPROFILE%\ghq\github.com\pollenjp\dotfiles-private`)。clone が無ければ、先に新しい PC の手順の 4. (`Install-Bootstrap.ps1 -Private`)
- ここに登録するのは、pollenjp のアカウントで private な repo を使う PC だけ。gh にログインしない PC・社用アカウントだけで gh を使う PC は
  登録せず、手元の `host.toml` のまま使う (dotfiles-private の `win/hosts/README.md`)
- 書く前に必ず人に確かめる (下の「確認の形」)。「登録して」と頼まれていても、何を書くかはまだ見せていない
- 秘密の値 (API キー・token・パスワード) を TOML に書かない。`[notion.tokens.*]`・`[claude.tokens.*]` の `item` は 1Password の参照
  (`op://…`) だけ
- 個人の値 (ユーザー名・PC の名前・公開鍵・IP) は dotfiles-private の中だけに書く。public な dotfiles の文書・PR に書かない

## どの会話が何をするか

| 手順 | する会話 |
| --- | --- |
| 1〜4 (調べる・下書き・確認・PR) | その Windows の PC の会話 (手元の `host.toml` はその PC にしか無い) |
| PR の CI が要約を足したかを見る | 同じ会話 (`gh` で見る) |
| merge | ユーザー |
| merge の後の Notion の sync | Linux の AI (pjp-docs-to-notion。Windows の AI で流せるようになるまで) |
| 5 (merge の後の手元) | その Windows の PC の会話 |

## 手順

### 1. 調べる

- **名前**: `"$env:USERNAME@$((hostname).ToLower())"`。runner が探す名前で、ファイル名になる (別の名前にしない。ユーザー名に空白が
  あってもそのまま)
- **今のホストの値**: `dotfiles check --steps bootstrap` の頭の「ホストの値: …」の行で、どのファイルを読んでいるか (手元の
  `host.toml` のはず) を見る
- **もう登録してあるか**: clone の `win/hosts/<名前>.toml` があれば登録済み。下の「登録した値を直す」へ
- **clone を進める**: `git -C <clone> fetch origin`。clone の main は書き換えない (`dotfiles --self-update` は、変更や upstream の無い
  branch がある clone を進めない)

### 2. 下書きを作って検査する

1. 手元の `host.toml` を scratchpad (会話の作業場所) に `<名前>.toml` として写す。頭に 1 行、何の PC の値かのコメントを足す
2. 中身を読み、人に聞くことを並べる (下の表)。推す値と理由を添える
3. `dotfiles check --host-file <下書き> --steps bootstrap` で検査する。知らないキー・道具の依存の欠け (`pjpPrivateRepos` に
   `windowsGh` が要る、など)・`[runner] min_version` の不足は、ここで終了コード 2 で止まる。止まったら直して流し直す。
   検査は下書きだけを読み、手元の `host.toml` には触らない

| 聞くこと | 目安 |
| --- | --- |
| `group` を `all` / `almost` にするか | `all` は runner の読む道具が全部 on、`almost` は `all` から `all` だけの道具 (`windowsCuaDriver`・`windowsPjpd`) を除いた全部が on になり、dotfiles に道具が増えると次の apply で勝手に入る。UAC や再起動の要る道具 (WSL・UTF-8 の文字コード・Voicemeeter など) も入る。何に頼っているかを TOML で見えるようにするなら、`minimum` のまま使う道具を `[tools]` に 1 つずつ `true` で書く (dotfiles-private の `win/hosts/README.md` の決まり)。どれにするかは人が決める |
| 登録に要る道具 | `windowsGh = true`・`pjpPrivateRepos = true` (ここに登録する PC の印)。足りなければ足す |
| 使う道具の足し引き | 道具の名前と中身は `win/README.md` の「ホストの値」と「runner の手順」の表。新しい PC の手作業を移した道具 (`windowsOnePassword`・`windowsPower`・`windowsWsl`・`windowsPrivacy` など) は、新しい PC の手順の 5. の表 |
| 値の表 | `[power]` (画面を消す・スリープ・休止状態の分とスクリーンセーバー)・`[wsl]` (distro と名前)・`[notion] profile`・`[sshd]` など、on にした道具の効く値。書かなければ README の既定 |
| `[runner] enable` | 書かない (やめた設定。runner がいつも全部の手順を流す。書いてあれば runner は読まずに警告するので、移すときに行を消す) |
| `[runner] min_version` | 書くなら、その TOML が要る dotfiles の版 (dotfiles-private の `win/hosts/README.md`) |
| token の宣言 | この PC に置く Notion の API キー・claude の token があれば、`[notion.tokens.*]`・`[claude.tokens.*]` に種類と 1Password の参照を書く (値は書かない)。既定のアカウントを token で起こすなら `[claude.tokens.personal]`・`[claude.tokens.work]` (素の claude の `default` は書けない) |

### 3. 確かめる (確認の形)

dotfiles-private に書く前に、この順で出す。答えが来るまで次へ進まない。

1. 何をするか: dotfiles-private に `win/hosts/<名前>.toml` を足す PR を出す。merge の後に手元の `host.toml` を退けるまで、runner は
   手元の値を使い続ける
2. 下書きの全文と、手元の `host.toml` との差 (`git diff --no-index <手元> <下書き>`)
3. `dotfiles check --host-file` の結果 (止まらなかったこと)
4. 聞くこと (上の表のうち決まっていないもの) を、推す値と理由を添えて
5. 問い: 「この内容で dotfiles-private に登録してよいですか」

### 4. PR を出す

- clone の main ではなく worktree に書く:
  `git -C <clone> worktree add <置き場> -b feat/win-host-<PC の名前> origin/main` (置き場は clone の外。worktree の場所の決まりが
  あればそれに従う)
- 確かめた下書きを `<置き場>/win/hosts/<名前>.toml` に置き、commit・push して `gh pr create` で PR を出す (gh の PR の作り方の
  決まりがあればそれに従う)
- PR の本文に書く: 手元の `host.toml` から移したこと・手元との差・`dotfiles check --host-file` の結果・要約は CI が出し直すこと・
  merge の後に Linux の AI が Notion の sync を流すこと・merge の後にこの PC で手元の `host.toml` を退けること
- **要約は自分で作らない** (Nix が要る)。push の後、CI (`host-summaries`) が `docs/hosts/` の commit を PR に足すのを
  `gh pr checks <PR>` と `gh pr view <PR> --json commits` で見る。数分で足されなければ (CI が動かない・落ちた)、報告に書き、
  要約は Linux の AI に出し直してもらう (pjp-dotfiles-register-host の「要約だけを出し直す」)
- merge は人がする

### 5. merge の後 (その PC)

1. `dotfiles --self-update` で clone を進める (dotfiles-private も進む)
2. 手元の `host.toml` を退ける。消さずに名前を変える (戻せるように):
   `Move-Item "$HOME\.config\dotfiles\host.toml" "$HOME\.config\dotfiles\host.toml.moved-$(Get-Date -Format yyyyMMdd)"`。
   退けないと、runner は 2 つのホストの値を見つけ、`dotfiles check` は ⚠ を出し、`dotfiles apply` は止まる
3. `dotfiles check` の頭の「ホストの値: …」が dotfiles-private の `win/hosts/<名前>.toml` になったことを見る
4. `dotfiles apply` を流す (UAC の確認は人が押す)。新しい PC の手順の続き (6.) へ

## 登録した値を直す

- 手順 1 の「clone を進める」の後、worktree を切って `win/hosts/<名前>.toml` を直す (clone の main では直さない)
- 直したファイルを `dotfiles check --host-file <worktree のファイル> --steps bootstrap` で検査し、今のファイルとの差 (`git diff`) と
  一緒に人に確かめてから commit・PR (手順 3・4 と同じ。要約は CI が出し直す)
- merge の後は `dotfiles --self-update` と `dotfiles apply` (手元の `host.toml` はもう無い)

## よくある誤り

| やりがちなこと | どうするか |
| --- | --- |
| clone の main の `win/hosts/` に直に置く | worktree に置く。main に置くと、PR の前から runner が 2 つの値を見て apply が止まり、`dotfiles --self-update` も clone を進めない |
| merge の前に手元の `host.toml` を退ける | runner の読む値が無くなる (check は既定で確かめ、apply は止まる)。clone を進めてから退ける |
| 手元の `host.toml` を消す | 名前を変えて残す (戻せるように) |
| `group = "all"` を黙って選ぶ | 道具が増えると勝手に入る。人に聞く |
| 検査をせずに PR を出す | `dotfiles check --host-file` で止まらないことを見てから |
| Windows で要約 (`docs/hosts/`) を作ろうとする・手で直す | 生成物で、Nix が要る。CI が出し直す。CI が動かなければ Linux の AI に頼む |
| Windows で Notion の sync を流そうとする | 今は流せない (Windows の AI の sync は別のチケットで足す)。merge の後に Linux の AI が流す |
| 秘密の値・個人の値を public な repo に書く | TOML は dotfiles-private の中だけ。token は 1Password の参照だけ |

## 関連

- dotfiles の `win/README.md`「ホストの値」(書き方・書ける値・道具の依存)
- dotfiles-private の `win/hosts/README.md`・新しい Windows の PC の手順 (`docs/runbooks/new-pc-windows.md`)・ADR 145 (要約を CI で
  出し直す)・ADR 111 (`windowsGh`・`pjpPrivateRepos`)・ADR 109 (設定グループ)
- pjp-dotfiles-register-host — Linux・macOS・WSL の home-manager のホストの登録と、要約だけを出し直す手順
- pjp-docs-to-notion — merge の後の Notion の sync
