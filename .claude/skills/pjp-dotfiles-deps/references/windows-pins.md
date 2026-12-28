# Windows に固定した版 (pins の `windows`)

dotfiles は Windows のアプリを版を固定して入れる。新しい版の候補と猶予ごとの上げ先は、依存の更新の skill が repo の口 (`deps.toml` の
`[[pins]]` の `windows`) から出す。どの版を入れるか (上げないかも) はユーザーが決めること。候補を出して推奨を添えるまでが Claude で、
黙って猶予より新しい版にしない。

- 人が読む形で出す: `nix/scripts/windows-pin-updates.sh --candidates [--grace 1,3,7] [<名前>…]` (gh のログインが要る。新しい版と出た日・URL・
  見送った理由・版を書くファイル・上げ方の `win/README.md` の節・見送りの一覧の場所が出る)
- winget で入れるものは winget の版だけを数える (GitHub にあって winget にまだ無い版は上げ先にならない)。gcloud の出た日は GCS に
  置かれた日時。ほかの引き方は `win/README.md` の「固定した版より新しい版の知らせ」
- 口の JSON で `error` のある名前は確かめられていない。その名前は上げず、わけを報告と PR の本文に書く
- 候補にも runner の知らせにも出ないものがある: winget のパッケージ ID の引っ越し (GitHub に出た版が winget に載らない)・版の付け方の変化・
  固定した版だけが winget から消えたこと。winget の名前は `nix/scripts/check-winget-version.sh <名前>` (引数は名前だけ) も 1 回ずつ流し、
  それを知らせる行があれば報告に書く (直し方は `win/README.md` の「winget の新しい版を確かめる」)
- `cua-driver` は口に載っていない。新しい版は runner の `pin-updates` の知らせか GitHub の release で確かめ、`win/README.md` の
  「Cua Driver の新しい版が出たとき」のとおり上げる

## 問い

会話で聞くとき (定期実行では聞かない。SKILL.md の「人が決めること」)。見送っていない新しい版がある名前ごとに 1 問にする。

- 選択肢は、猶予ごとの上げ先を重ねずに並べたもの (同じ版が 2 つの猶予の上げ先なら「2.1.323 (猶予 1・3 日)」のように 1 つにまとめる) と、
  「上げない」。出た日と URL を説明に添える
- 推奨は、`nix/release-age.nix` の `minimumReleaseAgeDays` の上げ先。その上げ先が無いなら「上げない」(その日数たつまで待つ)。推奨を先頭に
  置き、label の末尾に「(推奨)」を付けて、理由を説明に書く
- `starship` だけは、Linux の home-manager が入れる starship と同じ版を推奨にする (`nix eval --raw --inputs-from ./nix nixpkgs#starship.version`)。
  その版が猶予の上げ先に入っていなければ (winget にまだ無い・猶予の内側)、「上げない」の「今は決めない」を推奨にして、わけを説明に書く。
  flake.lock を上げて nixpkgs の starship が変わったときも、この問いで揃える
- 「上げない」なら続けて聞く: **見送る** (見送りの一覧に足す。今出ている新しい版は、次から候補にも runner の知らせにも出ない。理由も聞いて一覧に書く)
  か、**今は決めない** (何もしない。出てから 7 日たった版は、runner の `pin-updates` がまた知らせる)
- 話している相手がユーザーなら AskUserQuestion で聞く (1 回に 4 問・1 問に選択肢 4 つまで。溢れたら答えを受けてから続ける)。
  指揮役から動かされる子の会話では、問いと選択肢 (推奨を先頭に、理由つき) を報告に書いて止まる
- 答えを受けたら、決まったことを短く並べて返し、「直す所」へ進む。「今は決めない」だけなら、ここで終わる

## 直す所

決まった名前ごとに、`win/README.md` の節「<アプリの名前> の新しい版が出たとき」(herdr-app・herdr-core は「固定した版を上げる」、git・gh・pwsh・
vs-buildtools・rustup は「bootstrap の固定した版の新しい版が出たとき」。`--candidates` の「上げ方」の行にも出る) を読み、そのとおりに直す。
版を書く所・一緒に直す版の写し (「今は」・道具の表)・release notes で見る所・見送り方は、そこにある。節に書いていないことは次だけ:

| 名前 | 足すこと |
| --- | --- |
| `ghq` | `.github/workflows/win-runner.yml` が落とす公式の zip の版と sha256 も直す |
| `starship` | Linux と違う版を選ぶなら、わけを PR の本文に書く |
| `agy` | winget の manifest が `InstallerType: portable`・`Commands: [agy]`・`cli_windows_x64.exe` / `cli_windows_arm64.exe` のままかを見る |
| `thorium`・`glab` | winget の manifest の `ProductCode` と `Scope: user` が変わっていないかを見る |
| `aws-cli` | winget の manifest の `Scope: user` と `AWSCLIV2-User-<版>.msi` の構成が変わっていないかを見る |
| `orca` | winget の manifest の `ProductCode` が変わっていないか、`Scope` が書かれていないかを見る |

- 上げる前に release notes (CHANGELOG) を読み、設定・置き場所・更新の仕組みに触る変更が無いかを見る。気になる変更があれば、PR を出す前に
  ユーザーに伝える (定期実行なら PR の本文に書く)
- herdr-app を上げるときは、増えた・変わった既定のキーも同じ PR で `win/herdr-app/keys.json`・`keys.defaults.json` に写す (「固定した版を
  上げる」の 3。上げても既定のキーは足されないため)。公式の install.ps1 が写したときから変わっていないかも確かめる (同じ節の 4)
- winget の portable の道具 (`ntn`・`ghq`・`fzf`・`starship`・`mise`) は、`win/pins.json` の `tools.<名前>.package_id`・`version` を直し、上げる版の manifest
  (`microsoft/winget-pkgs` の `<ID>.installer.yaml`) の `Dependencies` が変わっていないかも見る。依存を入れる道具 (`--skip-dependencies` を
  付けない道具) に依存が増えたら、道具の表の `InstallerType` を `$null` にする (`win/README.md` の「道具を足す」の 3)
- テスト (名前ごとの ps1 のテストと build) は `deps.toml` の `[[checks]]` にあり、依存の更新の skill が PR の前に流す
- 見送るなら、その名前の見送りの一覧 (候補の JSON の `skip_file`) に 1 行足す。winget のものは「版 理由」、herdr-app・herdr-core は
  「app か core・版・理由」。今出ている新しい版を全部書く (1 つだけだと、残りの版でまた知らせる)
- 同じファイルを触る open の PR (`gh pr list --state open`) があれば、重ねずにユーザーに伝える
- PR の本文は、この repo の CLAUDE.md の「この repo の PR・commit に書くもの」に従う (ユーザーとのやり取りは書かない)。どの PR に入れるか
  (猶予どおりの上げ先・猶予より新しい版・見送り) は、依存の更新の skill の決まりに従う

## merge の後

ユーザーが Windows で PowerShell の `dotfiles --self-update apply` (手順の名前を `--steps` に渡すと絞れる) を流す。Linux・macOS の claude-code・
codex・herdr-core は `~/dotfiles/setup --self-update --update` で入る。PR を返すときに、上げた名前の行を添える。

| 名前 | `dotfiles --self-update apply` のあと |
| --- | --- |
| `ntn`・`ghq`・`fzf`・`starship`・`mise`・`claude-code`・`codex`・`glab`・`aws-cli`・`gcloud`・`mupdf`・`cua-driver` | runner が固定した版に揃える (UAC は出ない。昇格していない PowerShell で流す。昇格した会話では portable の道具が止まる)。その exe が動いていると ⚠ で止まるので、閉じてから `Install-<道具>` (名前は `Install-ClaudeCode`・`Install-CuaDriver` の形。claude-code は Claude Code の会話を全部閉じてから流す。mise は shims から起こした python などの間も動いている) |
| `agy`・`thorium`・`orca`・`tailscale` | 固定した版は、新しく入れるときの版。入っている版の方が新しければ揃っている扱い (下げない)。古ければ ⚠ が出るので、自動更新を待つ (agy・orca・tailscale) か、アプリを閉じてから、昇格していない PowerShell で `Install-<道具>` (`Install-Agy` の形。tailscale は UAC の確認が出て、上げる間は接続が切れる) |
| `openssh` | ⚠ が出る (入れ替えるホスト (`windowsOpenssh`) だけ)。動いている `ssh.exe` を閉じてから `Install-OpenSSH` (UAC が 1 回出る)。sshd を入れたマシン (`windowsSshd`) では、続けて `Install-Sshd` で揃える (上げ直した MSI が 22 番の受信の許可を有効に戻す。SSH でつないだ会話は入れ直す間に切れる) |
| `google-japanese-input` | ⚠ が出る。日本語入力を使っているアプリをできるだけ閉じてから `Install-GoogleJapaneseInput` (UAC の確認が出る) |
| `herdr-app`・`herdr-core` | 手順 `herdr-app` が揃え、`win/herdr-app/keys.json` に足したキーは続く `herdr-app-keys` が書き足す (Linux の `dotfiles.herdrApp.mods.enable` のホストは `~/dotfiles/setup --update` の `bootstrap-herdr-app`) |
| `git`・`gh` | 手順 `bootstrap` が、入っている版が古いときだけ上げる (道具ごとに UAC の「はい」を押す)。使っているプロセス (Git Bash・Claude Code の会話の git など) があれば上げずに ⚠ で並べるので、閉じてから `dotfiles apply --steps bootstrap`。SSH の会話では上げない (`win/README.md` の「古い Git と gh を上げる (-Upgrade)」) |
| `vs-buildtools`・`rustup` | 揃えない。bootstrap の `-Check` が ⚠ で出すずれを、`win/README.md` の「版のずれを手で揃える」の手順 (`--include-pinned` 付きの `winget upgrade`) で手で揃える |
| `pwsh` | 版を揃えない (7.6.0 より古くなければよい)。上げた版は、PowerShell 7 の入っていない Windows に bootstrap が入れる版 |

設定グループ・道具の switch でその名前を入れないマシン (`win/README.md` の「ホストの値」) では、runner は確かめも揃えもしない。

## 対象の外

SKILL.md の「範囲」の「外すもの」と、WSL・Linux の側の固定 (「上げ方」のほかの行)。CI (`winget-versions`・`herdr-app-installers`・
`codex-version`・`claude-code-version`・`gcloud-version`) は新しい版を知らせず、PR で書いた版が公式と合うかだけを確かめる
(`herdr-app-installers` は、hc の作りが変わっていないかも。`win/README.md` の「SSH からは hc の core を起こせないようにする」)。
