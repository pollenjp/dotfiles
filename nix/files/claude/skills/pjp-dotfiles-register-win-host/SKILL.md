---
name: pjp-dotfiles-register-win-host
description: >-
  Windows の PC のホストの値を、手元の %USERPROFILE%\.config\dotfiles\host.toml から dotfiles-private の
  win/hosts/<Windows のユーザー名>@<PC の名前>.toml へ移す (登録する) とき・登録した値を直すときに読む。新しい Windows の PC の手順の 5.
  (ホストの値を個人の設定にし、dotfiles-private に足す) をするとき、Windows で「この PC を dotfiles-private に登録して」「host.toml を
  dotfiles-private の管理に移して」「この PC の group を all にして」「この PC に道具 (windowsXxx) を足して」と言われたとき、dotfiles check が
  「ホストの値が 2 つある」と出したときにも読む。Linux・macOS・WSL の home-manager のホスト (nix/hosts/*.nix) は
  pjp-dotfiles-register-host の側。
metadata:
  pjp-pack: machine
---

# pjp-dotfiles-register-win-host

Windows の runner が読むホストの値を、手元の `%USERPROFILE%\.config\dotfiles\host.toml` から、private な dotfiles-private の
`win/hosts/<Windows のユーザー名>@<PC の名前>.toml` へ移す。書き方と書ける値は dotfiles の `win/README.md` の「ホストの値」が正。

## 前提

- Windows の PowerShell 7 の会話。`dotfiles` (PowerShell の関数。runner を起こす)・`git`・`gh` が使える
- gh に pollenjp のアカウントでログインし、bootstrap を `-Private` で流してある (dotfiles-private の clone がある。以下 `<clone>`。既定の置き場は
  `%USERPROFILE%\ghq\github.com\pollenjp\dotfiles-private`)。clone が無ければ、先に新しい PC の手順の 4. (`Install-Bootstrap.ps1 -Private`)
- ここに登録するのは、pollenjp のアカウントで private な repo を使う PC だけ。gh にログインしない PC・社用アカウントだけで gh を使う PC は
  登録せず、手元の `host.toml` のまま使う (dotfiles-private の `win/hosts/README.md`)
- 書く前に必ず人に確かめる (下の「確認の形」)。「登録して」と頼まれていても、何を書くかはまだ見せていない
- 秘密の値 (API キー・token・パスワード) を TOML に書かない。`[notion.tokens.*]`・`[claude.tokens.*]` の `item` は 1Password の参照
  (`op://…`) だけ
- 個人の値 (ユーザー名・PC の名前・公開鍵・IP) は dotfiles-private の中だけに書く。public な dotfiles の文書・PR に書かない

## どの会話が何をするか

手順 1〜5 は、その Windows の PC の会話がする (手元の `host.toml` はその PC にしか無い)。merge はユーザー、merge の後の Notion の sync
(pjp-docs-to-notion) は Linux の AI がする (Windows の AI は流さない)。

ホストの要約 (dotfiles-private の `docs/hosts/`) は Nix で作る生成物なので、Windows では作らず、手でも直さない。PR の CI
(workflow `host-summaries`) が出し直して、PR の branch に commit を足す。

## 手順

### 1. 調べる

- **名前**: `"$env:USERNAME@$((hostname).ToLower())"`。runner が探す名前で、ファイル名になる (別の名前にしない。ユーザー名に空白が
  あってもそのまま)
- **今のホストの値**: `dotfiles check --steps bootstrap` の頭の「ホストの値: …」の行で、どのファイルを読んでいるか (手元の
  `host.toml` のはず) を見る
- **clone を進める**: `git -C <clone> fetch origin`。clone の main は書き換えない (変更や upstream の無い branch があると、
  `dotfiles --self-update` が clone を進めない)
- **もう登録してあるか**: `git -C <clone> show 'origin/main:win/hosts/<名前>.toml'` で読めれば登録済み (clone の作業ツリーは古いことがある)。下の「登録した値を直す」へ

### 2. 下書きを作って検査する

1. 手元の `host.toml` を scratchpad (会話の作業場所) に `<名前>.toml` として写す。頭に 1 行、何の PC の値かのコメントを足す
2. 中身を読み、人に聞くことを並べる (下の表)。推す値と理由を添える
3. `dotfiles check --host-file <下書き> --steps bootstrap` で検査する (下書きだけを読み、手元の `host.toml` には触らない)。知らないキー・
   道具の依存の欠け (`pjpPrivateRepos` に `windowsGh` が要る、など)・`[runner] min_version` の不足は、終了コード 2 で止まる。直して流し直す

| 聞くこと | 目安 |
| --- | --- |
| `group` を `all` / `almost` にするか | 人が決める (黙って選ばない)。`all` は runner の読む道具が全部、`almost` は `all` だけの道具 (`windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval`・`windowsVsCode`) を除いた全部が on で、dotfiles に道具が増えると次の apply で勝手に入る。UAC や再起動の要る道具 (WSL・UTF-8 の文字コード・Voicemeeter など) も入る。何に頼っているかを TOML で見えるようにするなら、`minimum` のまま使う道具を `[tools]` に 1 つずつ `true` で書く (dotfiles-private の `win/hosts/README.md` の決まり) |
| 登録に要る道具 | `windowsGh = true`・`pjpPrivateRepos = true` (ここに登録する PC の印)。足りなければ足す |
| 使う道具の足し引き | 道具の名前と中身は `win/README.md` の「ホストの値」と「runner の手順」の表。新しい PC の手作業を移した道具 (`windowsOnePassword`・`windowsPower`・`windowsWsl`・`windowsPrivacy` など) は、新しい PC の手順の 5. の表 |
| 値の表 | `[power]` (画面を消す・スリープ・休止状態の分とスクリーンセーバー)・`[wsl]` (distro と名前)・`[notion] profile`・`[sshd]` など、on にした道具の効く値。書かなければ README の既定 |
| `[runner] enable` | 書かない (やめた設定。移すときに行を消す。書いてあれば runner は読まずに警告する) |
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

- clone の main ではなく worktree に書く (main に置くと、PR の前から runner が 2 つの値を見て apply が止まる):
  `git -C <clone> worktree add <置き場> -b feat/win-host-<PC の名前> origin/main` (置き場は clone の外。worktree の場所の決まりが
  あればそれに従う)
- 確かめた下書きを `<置き場>/win/hosts/<名前>.toml` に置き、commit・push して `gh pr create` で PR を出す (gh の PR の作り方の
  決まりがあればそれに従う)
- PR の本文に書く: 手元の `host.toml` から移したこと・手元との差・`dotfiles check --host-file` の結果・要約は CI が出し直すこと・
  merge の後に Linux の AI が Notion の sync を流すこと (報告にも書く)・merge の後にこの PC で手元の `host.toml` を退けること
- push の後、CI が `docs/hosts/` の commit を PR に足すのを `gh pr checks <PR>` と `gh pr view <PR> --json commits` で見る。数分で
  足されなければ (CI が動かない・落ちた) 報告に書き、Linux の AI に出し直してもらう (pjp-dotfiles-register-host の「要約だけを出し直す」)
- merge は人がする

### 5. merge の後 (その PC)

clone を進めてから手元を退ける (先に退けると、runner の読む値が無くなり apply が止まる)。

1. `dotfiles --self-update` で clone を進める (dotfiles-private も進む)
2. 手元の `host.toml` を退ける。消さずに名前を変える (戻せるように):
   `Move-Item "$HOME\.config\dotfiles\host.toml" "$HOME\.config\dotfiles\host.toml.moved-$(Get-Date -Format yyyyMMdd)"`。
   退けないと、runner は 2 つのホストの値を見つけ、`dotfiles check` は ⚠ を出し、`dotfiles apply` は止まる
3. `dotfiles check` の頭の「ホストの値: …」が dotfiles-private の `win/hosts/<名前>.toml` になったことを見る
4. `dotfiles apply` を流す (UAC の確認は人が押す)。新しい PC の手順の続き (6.) へ

## 登録した値を直す

- 手順 1 の「clone を進める」の後、worktree を切って `win/hosts/<名前>.toml` を直す (clone の main では直さない)
- 直したファイルを `dotfiles check --host-file <worktree のファイル> --steps bootstrap` で検査し、今のファイルとの差 (`git diff`) と
  一緒に人に確かめてから commit・PR (手順 3・4 と同じ)
- merge の後は `dotfiles --self-update` と `dotfiles apply` (手元の `host.toml` はもう無い)

## 関連

- dotfiles-private の `docs/runbooks/new-pc-windows.md` — 新しい Windows の PC の手順 (上の「新しい PC の手順」)
