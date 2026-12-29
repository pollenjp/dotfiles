---
name: pjp-dotfiles-deps
description: >-
  dotfiles (この repo) の依存の更新の、repo 固有の手順と設定。依存の更新の skill (repo の手入れの pack) が、この repo を流すときに段ごとに読む。
  「dotfiles を更新して」「dotfiles の依存を上げて」「dotfiles に package update して」「Windows に固定した版を上げて」と言われてこの skill を
  先に開いたら、ここから始めず、依存の更新の skill の流れで進める。閉包スキャンが whitelist に無い findings で止めたとき、Windows に固定した
  版 (win/ で入れる OpenSSH・Claude Code・herdr-app などの道具と、bootstrap の Git for Windows・gh・PowerShell 7・Visual Studio Build Tools・
  rustup) の上げ先を聞くとき、merge の後の反映 (setup・mise の go と node・Windows のアプリ) を案内するときに読む。
metadata:
  pjp-extends: deps
---

# pjp-dotfiles-deps

dotfiles の依存の更新の、この repo 固有の手順と設定 (repo の拡張)。依存の更新の skill (repo の手入れの pack) が、下の節を段ごとに読む。
設定は隣の `deps.toml` (flake.lock の道具・見ないパス・例外の片付け・Windows に固定した版の口・PR の前の確かめ) で、その skill の script が
読む。この skill だけで依存を上げる手順にはしていない。

- dotfiles の更新は、いつも worktree の PR で行う。`~/dotfiles/setup --flake-update --update` は打たない (この PC の checkout の
  `nix/flake.lock` を書き換えたまま止まり、`--self-update` が本体を pull しなくなる)。反映は merge の後にユーザーが打つ (「反映」)
- 閉包スキャンがゲートで止めたら `references/closure-scan.md`、Windows に固定した版を聞く・直す・merge の後の揃え方を案内するときは
  `references/windows-pins.md` を読む
- わけと仕組み: `nix/README.md` の「依存 (flake.lock) の更新」「猶予の日数と例外」「閉包のスキャンと pin↔先端の差分」「Cargo.lock の既知の
  脆弱性 (osv-scanner)」、`win/README.md` の「固定した版より新しい版の知らせ」

## 範囲

足すもの: Windows に固定した版 (`deps.toml` の `[[pins]]` の `windows`)。名前・固定した版・版を書くファイル・猶予ごとの上げ先は、repo の口
`nix/scripts/windows-pin-updates.sh` が出す (名前の一覧は `--help`)。

外すもの:

| 対象 | 扱い |
| --- | --- |
| 自作のアプリ: type-clipboard・op-reason・ask-reason・link-picker・pJPD・cc-pages | 公開からの猶予を置かず、それぞれの Release を出す流れで上げる (`win/README.md`・`nix/README.md` の「<名前> の新しい版を出したとき」)。type-clipboard は Smart App Control の評判の確かめも要る。op-reason・ask-reason は、WSL (`nix/pkgs/`) と Windows (`win/`) を同じ PR で上げる (取り決めの版がずれると、WSL の op が断られる・理由の窓が出ない) |
| PowerToys・winget のアプリ (`win/winget-app/Install-WingetApp.ps1` と runner の `steps/ensure.rs` の表) | 版を固定しない (入っていなければ入れるだけ。上げるのはアプリ自身か winget upgrade) |
| winget 自身 (`win/winget/Install-WinGet.ps1`) | 固定した版は下限で、新しい版を追いかけない。dotfiles の道具が新しい winget の動きを前提にするとき・直したい不具合があるときだけ、その PR で上げる (`win/README.md` の「winget の固定した版を上げる」) |
| `nix/pkgs/upstream/` | 期間付きの例外 (`fromUpstream`) の中身。上げずに、片付け (「上げ方」) で扱う。項目が無いあいだはディレクトリも無い |
| `nix/pkgs/herdr-core/`・`nix/pkgs/codex/`・`nix/pkgs/claude-code/` の fetchurl | 版は隣の `releases.json` に固定し、Windows に固定した版 (pins) で見る。印 `# release-source:` を置かない (build の確かめは `[[checks]]` のまま流れる) |
| `nix/pkgs/superpowers/` | agy・Codex に配る superpowers の skill。`release.json` の固定を、Claude Code の plugin の版と揃えて手で上げる (`nix/README.md` の「superpowers を agy・Codex に配る」) |
| mise のグローバルの道具 (go・node・usage) | repo に版を書いていない。ここでは上げず、merge の後の反映で案内する (「反映」)。claude は mise でなく pins の claude-code |
| Windows の mise の道具 (`win/mise/dotfiles-tools.toml` の bottom・go・jq・node) | 版は repo に固定しているが、repo の口に入れていない (新しい版は Windows の runner の手順 `mise-tools` が知らせる)。上げるときは `win/README.md` の「mise で入れる道具」の「上げるとき」 |

ほかの対象 (`nix/flake.lock`・印 `# release-source:` のある `nix/pkgs/ntn`・GitHub Actions・Go の検査の道具の `.github/mise.toml` と `mise.lock`) は、
依存の更新の skill のいつもの扱いのまま。`go.mod` の `go` の行は下限で、標準ライブラリの脆弱性でも上げない (上げるのは `.github/mise.toml` の go と、
`nix/flake.lock` の nixpkgs。わけは `nix/README.md` の「CI」)。

## 人が決めること

### 閉包スキャンの findings

flake.lock を上げる `update` の最後に、閉包スキャンがゲートとして挟まる。whitelist (`nix/vulnxscan-whitelist.csv`) に無い findings があると
落ちる。

- 会話: `references/closure-scan.md` の「切り分け」で全件を A (誤マッチ) と B (実在) に分け、表を出して止まり、2 択 (pin を動かす・
  意図して受け入れる) をユーザーに聞く。承認を得るまでしないことも、そこにある
- 定期実行: 聞かない。切り分けの表を PR の本文とチケットに書いて終わる。whitelist には足さない (PR は CI の閉包スキャンで赤いまま残り、
  人が決める)
- スキャナ (sbomnix) を組めずに止まったときは、findings の話ではない (`references/closure-scan.md` の「スキャナ (sbomnix) を組めずに止まったとき」)

### Windows に固定した版

`deps.toml` の `ask = "interactive"`。どの版を入れるか (上げないかも) はユーザーが決める。猶予より新しい版を黙って選ばない。

- 会話: 見送っていない新しい版がある名前ごとに 1 問 (形は `references/windows-pins.md` の「問い」)
- 定期実行: 聞かない。猶予 (`nix/release-age.nix` の `minimumReleaseAgeDays`) どおりの上げ先だけを上げ、猶予の内側の新しい版は PR の本文に
  候補として並べる

### Cargo.lock の advisory の受け入れ

CI の `cargo-lock-vulns` は、git が追う `Cargo.lock` に受け入れていない advisory があれば、重大度を問わず落ちる (要対応の線より広い)。
受け入れは、その `Cargo.lock` の隣の `osv-scanner.toml` の `[[IgnoredVulns]]` (id・ignoreUntil (90 日先まで)・reason。書き方は `nix/README.md`
の「Cargo.lock の既知の脆弱性 (osv-scanner)」)。依存の更新の osv-scanner も同じファイルを読む。

- 直した版が猶予の内側にしか無い・無い・major をまたぐ advisory を、直さずに受け入れるか (期限と理由) は人が決める。会話では、
  直した版と公開日・猶予が明ける日を並べて聞く。定期実行では聞かず、足さない (PR の本文とチケットに案を書く)
- 受け入れを足す・延ばすときは、ほかと混ぜない人の判断の PR (`Dependency-Refresh` の trailer なし) にする。直したら同じ PR で項目を消す

## 上げ方

| 対象 | すること |
| --- | --- |
| flake.lock | `nix/scripts/flake-lock-age.sh update "$PWD/nix"` (ディレクトリは絶対パスか `./…`)。素の `nix flake update`・`nix flake lock` は使わない。猶予の日数と期間付きの例外は `nix/release-age.nix` (書き方は `nix/README.md` の「猶予の日数と例外」)。例外を足すのは人の判断 |
| 例外の片付け | `nix/release-age.nix` の消し時の過ぎた項目を消す。`fromUpstream` は lock の nixpkgs の版が追いついたら、項目と `nix/pkgs/upstream/<pkg>.nix` を一緒に消す (消し時は依存の更新の skill が出す) |
| `nix/pkgs/ntn` (印のある fetchurl) | 依存の更新の skill の apply が版と hash を書く。残った古い版 (コメントなど) は、その skill が出す「手で直す」の行に従う |
| Windows に固定した版 | 決まった版を、名前ごとの直す所に書く。上げる前に release notes を読み、見送るなら見送りの一覧に足す (`references/windows-pins.md` の「直す所」) |

- AI coding agent (`agy`・`claude-code`・`codex`) の版が替わる PR では、新しい版で使えるモデルも見る。release notes に新しいモデル・既定の
  モデルの替わりがあれば PR の本文に書き、agent-selector の選択肢と既定を直すかは repo skill `pjp-agent-models-check` の流れで決める
  (定期実行では聞かず、PR の本文に書くだけにする)

## 確かめ方

`deps.toml` の `[[checks]]` は、依存の更新の skill が PR の前に変わったパスで選んで流す。ここには、それで書けない確かめだけを書く。

- Google 日本語入力: Windows で上げて設定を読み書きできるかを確かめてから merge する (`win/README.md` の「Google 日本語入力」の「版を上げる」の
  2〜4)。読み書きできなければ見送る
- OpenSSH: 入れずに試す手順がある (`win/README.md` の「OpenSSH の新しい版が出たとき」)
- Google Cloud CLI (gcloud): 本物の zip を一時の置き場所へ入れて確かめる (`win/README.md` の「Google Cloud CLI (gcloud) の新しい版が出たとき」)
- この 3 つは Windows の手元でしかできないので、上げた PR の本文に書いて人に任せる (日本語入力は「merge の前に Windows で確かめる」と書く。
  Claude はこの PC の Windows 側を書き換えない)
- 閉包スキャンは、flake.lock を上げる `update` が挟むゲートだけ (別には流さない)
- PR を出すと、CI の `nix` (lint・lock-age・閉包スキャン) と、触った所に応じて `winget-versions`・`herdr-app-installers`・`codex-version`・
  `claude-code-version`・`gcloud-version` (書いた版が公式と合うか。新しい版があっても落ちない)・`cargo-lock-vulns`・`go` が走る。落ちたら
  直すか、直せなければ PR の本文に書く

## 反映

merge の後に、ユーザーが各マシンで打つ。Claude は打たない (その PC の環境を書き換える)。PR を返すときに、ここを添える。

```sh
~/dotfiles/setup --self-update --update
```

- flake.lock・`nix/pkgs/ntn`・Linux の herdr-core・claude (`nix/pkgs/claude-code`)・codex は、この switch で入る
- Windows に固定した版は setup が触らない。Windows で `dotfiles --self-update apply` を流す。名前ごとの揃い方は `references/windows-pins.md` の
  「merge の後」
- mise のグローバルの go・node は setup が上げない (agy だけ猶予 1 日で上げる)。依存の更新の skill の PC の範囲の案 (上げ先と打つコマンド) を
  見せ、ユーザーの了承を得てから `mise up go node` を打つ (mise の猶予が効く)。了承が無ければ打たない。Windows の mise の道具 (bottom・go・jq・node) は `mise up` で上げず、
  `win/mise/dotfiles-tools.toml` の版を上げる PR の merge の後に `dotfiles --self-update apply` が入れる
- 設定グループ・道具の switch で入れないホスト (`nix/README.md` の「設定グループ」) では、その道具を setup も switch も runner も揃えない
