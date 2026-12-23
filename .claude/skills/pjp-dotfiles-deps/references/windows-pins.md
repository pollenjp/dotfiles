# Windows に固定した版 (pins の `windows`)

dotfiles は Windows のアプリを版を固定して入れる (`win/README.md` の「固定した版より新しい版の知らせ」)。対象は OpenSSH・
Google 日本語入力・ntn・Claude Code・Tailscale・ghq・fzf・starship・mise (`mise`)・Codex CLI (`codex`)・Antigravity (agy) (`agy`)・Thorium Reader (`thorium`)・Orca (`orca`)・GitLab CLI (glab) (`glab`)・AWS CLI (`aws-cli`)・Google Cloud CLI (gcloud) (`gcloud`)・Cua Driver (`cua-driver`)・herdr-app・herdr-core と、新しい Windows で最初に流す bootstrap (`win/bootstrap/Install-Bootstrap.ps1`) が
入れる Git for Windows (`git`)・GitHub CLI (`gh`)・PowerShell 7 (`pwsh`)・Visual Studio Build Tools 2022 (`vs-buildtools`)・rustup (`rustup`)。新しい版の候補と猶予ごとの上げ先は、依存の更新の skill が repo の口
(`deps.toml` の `[[pins]]` の `windows`。`nix/scripts/windows-pin-updates.sh --candidates --json`) から出す。どの版を
入れるか (上げないかも) はユーザーが決めること。候補を出して推奨を添えるまでが Claude で、黙って猶予より新しい版にしない。

- 人が読んで確かめるなら、同じ候補を文で出せる: `nix/scripts/windows-pin-updates.sh --candidates [--grace 1,3,7] [<名前>…]`
  (gh のログインが要る。見送った版の理由・上げ方の README の節・見送りの一覧の場所も出る)
- 出た日は、OpenSSH・Claude Code・git・gh・codex が GitHub の release、Google 日本語入力・ntn・Tailscale・ghq・fzf・starship・mise・agy・thorium・orca・glab・aws-cli・pwsh・vs-buildtools・rustup が winget-pkgs に
  載った日、gcloud が GCS のオブジェクト作成日時 (`timeCreated`)、herdr-app・herdr-core が成果物の Last-Modified。winget で入れるものは winget の版だけを数える (GitHub にあって winget にまだ無い版は上げ先にならない)。
  codex は GitHub の release の tag `rust-v<X.Y.Z>`、Claude Code は tag `v<X.Y.Z>` (どちらも alpha などの後ろの付かない形) の版を数える
- 口の JSON で `error` のある名前は確かめられていない。その名前は上げず、わけを報告と PR の本文に書く

## 問い

会話で聞くとき (`ask = "interactive"`)。定期実行では聞かない (SKILL.md の「人が決めること」)。

名前ごとに 1 問にする (見送っていない新しい版がある名前だけ)。

- 選択肢は、猶予ごとの上げ先を重ねずに並べたもの (同じ版が 2 つの猶予の上げ先なら 1 つにまとめ、「2.1.323 (猶予 1・3 日)」の
  ように書く) と、「上げない」。出た日と URL を説明に添える
- 推奨は、`nix/release-age.nix` の `minimumReleaseAgeDays` (dotfiles の遅延の日数。今は 7) の上げ先。その上げ先が無いなら
  「上げない」を推奨にする (その日数たつまで待つ)。推奨を先頭に置き、label の末尾に「(推奨)」を付けて、理由を説明に書く
- `starship` だけは、Linux の home-manager が入れる starship と同じ版を推奨にする (`nix eval --raw --inputs-from ./nix nixpkgs#starship.version`)。その版が
  猶予の上げ先に入っていなければ (winget にまだ無い・猶予の内側)、「上げない」の「今は決めない」を推奨にして、わけを説明に書く。flake.lock を上げて
  nixpkgs の starship が変わったときも、この問いで揃える
- 「上げない」なら続けて聞く: **見送る** (見送りの一覧に足す。今出ている新しい版は、次から runner も CI も知らせない) か、
  **今は決めない** (何もしない。出てから 7 日たった版は、Windows の runner の `pin-updates` が次の check・apply でもまた知らせる)。見送るなら
  理由も聞く (一覧に書く)
- 話している相手がユーザーなら AskUserQuestion で聞く (1 回に 4 問・1 問に選択肢 4 つまで。溢れたら答えを受けてから続ける)。
  指揮役から動かされる子の会話では、依存の更新の skill の決まりどおり、問いと選択肢 (推奨を先頭に、理由つき) を報告に書いて止まる
- 答えを受けたら、決まったことを短く並べて返し、「直す所」へ進む。「今は決めない」だけなら、ここで終わる

## 直す所

| 名前 | 版を書く所 | 一緒に直す所 | 上げ方 (`win/README.md`) |
| --- | --- | --- | --- |
| `openssh` | `win/openssh/Install-OpenSSH.ps1` の `-Version` の既定値 | 「OpenSSH」の冒頭の「今は」 | 「OpenSSH の新しい版が出たとき」(入れずに試す手順がある) |
| `google-japanese-input` | `win/google-japanese-input/Install-GoogleJapaneseInput.ps1` の同じ所 | (README に版は書いていない) | 「Google 日本語入力の新しい版が出たとき」(「版を上げる」の 1〜5。Windows で上げて設定を読み書きできるかを確かめてから merge する) |
| `ntn` | `win/ntn/Install-Ntn.ps1` の同じ所 | 「ntn」の「今は」 | 「ntn の新しい版が出たとき」 |
| `claude-code` | `nix/pkgs/claude-code/releases.json` の版と 5 つの target の sha256 (CI の `claude-code-version` か `nix/scripts/check-claude-code-version.sh` が、署名を確かめた `SHASUMS256.txt` から出す値。Linux と macOS の `nix/pkgs/claude-code` も同じファイルを読むので、Windows と一緒に上がる) | 「Claude Code」の道具の表の版 | 「Claude Code の新しい版が出たとき」(release notes で Windows・PowerShell tool・設定・自動更新・インストールの置き場所に触る変更が無いかを見る。Windows の exe の署名の発行先・発行元、署名の鍵が替わったときの手もそこ) |
| `tailscale` | `win/tailscale/Install-Tailscale.ps1` の同じ所 | 「Tailscale」の「今は」 | 「Tailscale の新しい版が出たとき」(固定した版は新しく入れるときの版。入っている Tailscale は自動更新で上がるので、上げ遅れても困るのは新しいマシンだけ) |
| `ghq`・`fzf` | `win/ghq/Install-Ghq.ps1`・`win/fzf/Install-Fzf.ps1` の同じ所 | 「ghq・fzf」の道具の表の版。ghq は `.github/workflows/win-runner.yml` が落とす公式の zip の版と sha256 も | 「ghq・fzf の新しい版が出たとき」(cdrepo が使う `ghq list`・`ghq root` の出力と、`fzf -1 +m` の振る舞いが変わっていないか。fzf は winget の manifest に portable の zip が残っているか (`--installer-type portable`)) |
| `starship` | `win/starship/Install-Starship.ps1` の同じ所 | 「starship」の今の版 | 「starship の新しい版が出たとき」(上げる版は Linux の home-manager が入れる starship (`nix/flake.lock` の nixpkgs。`nix eval --raw --inputs-from ./nix nixpkgs#starship.version`) と揃える方向で選び、違う版を選ぶならわけを PR の本文に書く。PowerShell の init (`src/init/starship.ps1`) が ViModeChangeHandler を包む形が変わっていないか (`dotfiles.ps1` の Vi モードが前提にする)・`nix/files/starship.toml` が警告なしで読めるか・winget の manifest に portable の zip が残っているか) |
| `mise` | `win/mise/Install-Mise.ps1` の同じ所 | 「mise」の道具の表の版 | 「mise の新しい版が出たとき」(winget-pkgs に載って 7 日以上たった版を選ぶ。release notes で Windows の shims (`mise-shim.exe`・`windows_shim_mode`)・`mise.lock` の形・`win/mise/dotfiles-settings.toml` の設定の名前に触る変更が無いかを見る。winget の manifest の zip の中の形 (`mise\bin\mise.exe`・`mise-shim.exe`) と依存 (VCRedist だけで、`--skip-dependencies` で入れずに済むか) を見る) |
| `codex` | `nix/pkgs/codex/releases.json` の版と 5 つの target の sha256 (release の `codex-package_SHA256SUMS` の値。Linux と macOS の `nix/pkgs/codex` も同じファイルを読むので、Windows と一緒に上がる) | 「Codex CLI」の道具の表の版 | 「Codex CLI の新しい版が出たとき」(release notes で package の形 (`codex-package.json`・`bin`・`codex-path`・`codex-resources`)・sandbox・helper に触る変更が無いかを見る。Linux の package は cosign の署名でも確かめられる) |
| `agy` | `win/agy/Install-Agy.ps1` の同じ所 | 「Antigravity (agy)」の道具の表の版 | 「Antigravity (agy) の新しい版が出たとき」(固定した版は新しく入れるときの版。入っている agy は自動更新で上がる。winget の manifest が `InstallerType: portable`・`Commands: [agy]`・`cli_windows_x64.exe` / `cli_windows_arm64.exe` のままかを見る) |
| `thorium` | `win/thorium/Install-Thorium.ps1` の同じ所 | 「Thorium Reader」の「今は」 | 「Thorium Reader の新しい版が出たとき」(固定した版は新しく入れるときの版。user スコープの nullsoft installer で UAC は出ない。winget の manifest の `ProductCode` と `Scope: user` (`/currentuser`) が変わっていないかを見る) |
| `orca` | `win/orca/Install-Orca.ps1` の同じ所 | 「Orca」の「今は」 | 「Orca の新しい版が出たとき」(winget-pkgs に載って 7 日以上たった最新の版を選ぶ。ほぼ毎日版が出る。固定した版は新しく入れるときの版で、入れた後は Orca が自分で上げる。per-user の nullsoft installer で UAC は出ない。winget の manifest の `ProductCode` が変わっていないか、`Scope` が書かれていないかを見る) |
| `glab` | `win/glab/Install-Glab.ps1` の同じ所 | 「GitLab CLI (glab)」の「今は」 | 「GitLab CLI (glab) の新しい版が出たとき」(winget-pkgs に載って 7 日以上たった最新の版を選ぶ。user スコープの Inno Setup installer で UAC は出ない。winget の manifest の `ProductCode` と `Scope: user` (`/CURRENTUSER`) が変わっていないかを見る) |
| `aws-cli` | `win/aws-cli/Install-AwsCli.ps1` の同じ所 | 「AWS CLI」の「今は」 | 「AWS CLI の新しい版が出たとき」(winget-pkgs に載って 7 日以上たった最新の版を選ぶ。user スコープの WiX MSI installer で UAC は出ない。winget の manifest の `Scope: user` と `AWSCLIV2-User-<版>.msi` の構成が変わっていないかを見る) |
| `gcloud` | `win/gcloud/Install-Gcloud.ps1` の `-Version` の既定値と `Get-GcloudReleases` の SHA-256 | 「Google Cloud CLI (gcloud)」の「今は」 | 「Google Cloud CLI (gcloud) の新しい版が出たとき」(GCS の `cloud-sdk-release` に公開されて 7 日以上たった版を選び、`google-cloud-sdk-<版>-windows-x86_64-bundled-python.zip` をダウンロードして SHA-256 を実測・固定する) |
| `cua-driver` | `win/cua-driver/Install-CuaDriver.ps1` の `-Version` の既定値と `Get-CuaDriverReleases` の SHA-256 | 「Cua Driver」の「今は」 | 「Cua Driver の新しい版が出たとき」(GitHub の `trycua/cua` の release の tag `cua-driver-rs-v<X.Y.Z>` で公開から 7 日以上たった版を選び、公式 `SHA256SUMS` と実測 SHA-256 の一致・zip 内の 6 ファイル構成・`--text-only` と環境変数 4 点の仕様変更が無いかを確かめる。`windows-pin-updates.sh` には未登録のため、runner の `pin-updates` の知らせまたは GitHub Release から直接確認する) |
| `herdr-app`・`herdr-core` | `nix/pkgs/herdr-core/releases.json` の版と sha256 (core は 3 つの target と generation) | 「herdr-app を入れる」の「今は」。app を上げるなら、Windows で効く新しい既定のキーを `win/herdr-app/keys.json` に (dotfiles のキーと重なる既定のキーは、その既定の値を `win/herdr-app/keys.defaults.json` に) | 「固定した版を上げる」(sha256・core_min・generation・ソースが取得元の変数を読むか・既定のキーの増えを確かめる) |
| `git`・`gh`・`pwsh`・`vs-buildtools`・`rustup` | `win/bootstrap/Install-Bootstrap.ps1` の名前ごとの param (`-GitVersion`・`-GhVersion`・`-PwshVersion`・`-VsBuildToolsVersion`・`-RustupVersion`) の既定値 | 「bootstrap (新しい Windows で最初に流す)」の道具の表の版 | 「bootstrap の固定した版の新しい版が出たとき」(Build Tools はワークロードと部品の ID が残っているか、rustup は `--default-host x86_64-pc-windows-msvc --default-toolchain none` と自己更新の止めが効くかも見る。pwsh は 7.6 の線 (MSI がある。普段のアカウントが管理者でない PC には MSI で入れる) の版だけが候補に出る。線を移すなら、MSIX の package の名前と MSI があるかを確かめて `check-winget-version.sh` の `series_re` と runner の `series` も直す) |

- テスト (名前ごとの ps1 のテストと herdr-core の build) は `deps.toml` の `[[checks]]` にあり、依存の更新の skill が PR の前に流す
- winget の portable の道具で共通の枠 (`win/winget/WingetPortable.ps1`) を使うものは、上げる版の manifest (`microsoft/winget-pkgs` の
  `<ID>.installer.yaml`) の依存 (`Dependencies`) が変わっていないかも見る。依存を入れる道具 (`--skip-dependencies` を付けない道具) に依存が増えたら、
  道具の表の `InstallerType` を `$null` にする (名指ししたままだと winget が `--installer-type` を依存の解決にも効かせ、burn しか無い VCRedist などで
  `0x8A150104` で落ちる。`win/README.md` の「道具を足す」の 3)
- 上げる前に、その節のとおり release notes (CHANGELOG) を読み、設定・置き場所・更新の仕組みに触る変更が無いかを見る。気になる
  変更があれば、PR を出す前にユーザーに伝える (定期実行なら PR の本文に書く)
- herdr-app (app) を上げるときは、既定のキーが増えた・変わったかも見る。dotfiles (Windows の runner の `herdr-app-keys` と、Linux の
  `dotfiles.herdrApp.mods.enable` のホストの setup の手順 `bootstrap-herdr-app`) がキーを書き足した keys.json には、herdr-app を上げても新しい既定の
  キーが足されない (`win/README.md` の「herdr-app のキー」)。上げる版までの `herdrdev/herdr-app` の
  `CHANGELOG.md` (herdr-app の更新ノート What's new と同じ中身) で、keys.json に触れた項 (「if you edited keys.json, add …」など) を探し、
  Windows か Linux で効くキー (macOS だけの `cmd-` のキーは除く。`win/herdr-app/keys.json` はどちらにも書き足すので、片方の OS だけの項は
  もう片方で困らないかも見る) を同じ PR で `win/herdr-app/keys.json` の同じ section に足す。dotfiles の
  キーと同じ section の同じキーなら keys.json には足さず、その既定の値を `win/herdr-app/keys.defaults.json` に書く。細かい section (`terminal`
  など) に dotfiles のキーと同じキーが増えたとき・足さないと決めたキー・Windows か Linux で効くキーが無かったことは、PR の本文に書く (手順の細部は
  `win/README.md` の「固定した版を上げる」の 3)。runner の新しい版の知らせ (`pin-updates`) も、herdr-app の行があれば末尾に同じ注意を添える
- 見送るなら、その名前の見送りの一覧に 1 行足す (候補の JSON の `skip_file`)。winget のものは「版 理由」、herdr-app・herdr-core は
  「app か core・版・理由」。今出ている新しい版を全部書く (1 つだけだと、残りの版でまた知らせる)
- 同じファイルを触る open の PR (`gh pr list --state open`) があれば、重ねずにユーザーに伝える
- PR の本文は、この repo の CLAUDE.md の「この repo の PR・commit に書くもの」に従う (変えたこと・確かめたこと・反映の仕方。
  ユーザーとのやり取りは書かない)。どの PR に入れるか (猶予どおりの上げ先・人が猶予より新しい版を選んだとき・見送ったとき) は、
  依存の更新の skill の決まりに従う

## merge の後

Windows に固定した版は、Windows の runner が揃える。ユーザーが Windows で PowerShell の `dotfiles --self-update apply` (3 つの clone を
進めてから `dotfiles apply`) を流す (`win/README.md` の「clone を進める (dotfiles --self-update)」)。Linux のホストの herdr-core は
`~/dotfiles/setup --self-update --update` (switch) で入る。名前ごとに揃い方が違うので、PR を返すときに添える。

| 名前 | dotfiles apply のあと |
| --- | --- |
| `ntn` | `dotfiles apply` が揃える。exe が動いていると ⚠ で止まるので、閉じてから `Install-Ntn` |
| `claude-code` | Windows の runner の手順 `claude-code` が入れて揃える (ホストの値の `[tools] windowsClaudeCode` が on のマシンだけ)。Windows で Claude Code の会話を全部閉じ、昇格していない PowerShell で `dotfiles --self-update apply` (`--steps claude-env,claude-code` で絞れる) を流すと、新しい版の zip を落として入れ替える (UAC の確認は出ない)。`claude.exe` が動いていると ⚠ で止まるので、会話を閉じてから `Install-ClaudeCode`。Linux と macOS のホストは `~/dotfiles/setup --self-update --update` (switch) で入る |
| `openssh` | 差が ⚠ で出る (固定した版に入れ替えるホスト (`windowsOpenssh`) だけ。off のホストは Windows に初めからある OpenSSH のまま)。Windows で動いている `ssh.exe` (ssh の接続など) を閉じてから `Install-OpenSSH` (UAC が 1 回出る)。sshd を入れたマシン (`windowsSshd`) では Server も一緒に入れ直るので、続けて `Install-Sshd` で揃える (上げ直した MSI が 22 番の受信の許可を有効に戻す。SSH でつないだ会話は入れ直す間に切れる) |
| `google-japanese-input` | 差が ⚠ で出る。日本語入力を使っているアプリをできるだけ閉じてから `Install-GoogleJapaneseInput` (UAC の確認が出る) |
| `tailscale` | 入っている版の方が新しければ揃っている扱い (※ だけ)。古ければ差が ⚠ で出るので、Tailscale の自動更新を待つか `Install-Tailscale` (UAC の確認が出て、上げる間 Tailscale の接続が少しの間切れる)。新しいマシンは `dotfiles apply` が固定した版で入れる |
| `ghq`・`fzf` | Windows の runner の手順 `ghq`・`fzf` が入れる。Windows で `dotfiles --self-update apply` (clone を進めてから流す。`--steps ghq,fzf` で絞れる) を流すと揃える。exe が動いていると (別の端末の cdrepo の選ぶ画面など) ⚠ で止まるので、閉じてから `Install-Ghq`・`Install-Fzf` |
| `starship` | ghq・fzf と同じ (Windows の runner の手順 `starship` が入れる。`--steps starship` で絞れる)。starship.exe はプロンプトを描く間だけ動くので、ふつうは止まらない。止まったら描き終わらないプロンプトを閉じてから `Install-Starship` |
| `mise` | ghq・fzf と同じ (Windows の runner の手順 `mise` が入れる。`--steps mise` で絞れる)。shims から起こした python などが動いている間は、その下で `mise.exe` も動くので ⚠ で止まる。終えてから `Install-Mise`。shims は次の `mise install`・`mise reshim` で新しい版から作り直される (前の shims もそのまま動く) |
| `codex` | Windows の runner の手順 `codex` が入れる (ホストの値の `[tools] windowsCodex` が on のマシンだけ)。Windows で `dotfiles --self-update apply` (`--steps codex` で絞れる) を流すと、新しい版の package を落として入れ替える (UAC の確認は出ない。前に winget で入れたものが残っていれば外すので、昇格していない PowerShell で流す)。codex が動いていると ⚠ で止まるので、会話を終えてから `Install-Codex`。Linux と macOS のホストは `~/dotfiles/setup --update` (switch) で同じ版が入る |
| `agy` | Windows の runner の手順 `agy` が入れる (ホストの値の `[tools] windowsAgy` が on のマシンだけ)。入っている版の方が新しければ揃っている扱い (下げない)。古ければ差が ⚠ で出るので、自動更新を待つか、動いている agy を終えてから昇格していない PowerShell で `Install-Agy` を打つ。新しいマシンは `dotfiles apply` が固定した版で入れる |
| `thorium` | Windows の runner の手順 `thorium` が入れる (ホストの値の `[tools] windowsThorium` が on のマシンだけ)。入っている版の方が新しければ揃っている扱い (下げない)。古ければ差が ⚠ で出るので、Thorium Reader を閉じてから PowerShell で `Install-Thorium` を打つ (user スコープで UAC は出ない)。新しいマシンは `dotfiles apply` が固定した版で入れる |
| `orca` | Windows の runner の手順 `orca` が入れる (ホストの値の `[tools] windowsOrca` が on のマシンだけ)。入れた後は Orca が自分で上げるので、入っている版の方が新しいのがふつう (揃っている扱いで下げない)。古ければ差が ⚠ で出るので、Orca を閉じてから PowerShell で `Install-Orca` を打つ (UAC は出ない)。新しいマシンは `dotfiles apply` が固定した版で入れる |
| `glab` | Windows の runner の手順 `glab` が入れて揃える (ホストの値の `[tools] windowsGlab` が on のマシンだけ。既定は almost・all で on、minimum で off)。Windows で `dotfiles --self-update apply` (`--steps glab` で絞れる) を流すと固定した版へ揃える (user スコープで UAC は出ない)。`glab.exe` が動いていると ⚠ で止まるので、終わらせてから `Install-Glab` |
| `aws-cli` | Windows の runner の手順 `aws-cli` が入れて揃える (ホストの値の `[tools] windowsAwsCli` が on のマシンだけ。既定は almost・all で on、minimum で off)。Windows で `dotfiles --self-update apply` (`--steps aws-cli` で絞れる) を流すと固定した版へ揃える (user スコープで UAC は出ない)。`aws.exe` が動いていると ⚠ で止まるので、終わらせてから `Install-AwsCli` |
| `gcloud` | Windows の runner の手順 `gcloud` が入れて揃える (ホストの値の `[tools] windowsGcloud` が on のマシンだけ。既定は almost・all で on、minimum で off)。Windows で `dotfiles --self-update apply` (`--steps gcloud` で絞れる) を流すと GCS の zip を SHA-256 検証して `%LOCALAPPDATA%\Programs\google-cloud-sdk` へ展開し直す (UAC は出ない)。置き場所のプロセスが動いていると ⚠ で止まるので、終わらせてから `Install-Gcloud` |
| `cua-driver` | Windows の runner の手順 `cua-driver` が入れる (ホストの値の `[tools] windowsCuaDriver` が on のマシンだけ。グループ `all` のみ on、`almost`・`minimum` では off)。Windows で `dotfiles --self-update apply` (`--steps cua-driver` で絞れる) を流すと固定版へ揃える (UAC は出ない)。`cua-driver.exe` 等が動いていると ⚠ で止まるので、操作を終えてから `Install-CuaDriver` |
| `herdr-app`・`herdr-core` | `dotfiles apply` の手順 `herdr-app` が揃える (Linux のホストは switch で新しい herdr-core と herdr-app が入る)。`win/herdr-app/keys.json` にキーを足したなら、続く手順 `herdr-app-keys` が書き足す (`--steps herdr-app-keys` で絞れる。Linux の `dotfiles.herdrApp.mods.enable` のホストは `~/dotfiles/setup --update` の手順 `bootstrap-herdr-app`) |
| `git`・`gh`・`pwsh`・`vs-buildtools`・`rustup` | 新しい Windows は、bootstrap が新しい版で入れる。入っている Windows の `git`・`gh` は、Windows で `dotfiles --self-update apply` を流すと、runner の手順 `bootstrap` が上げる (`Install-Bootstrap.ps1 -Upgrade`。入っている版が古いときだけで、下げない。道具ごとに UAC の確認が出るので「はい」を押す。Git Bash・Windows の Claude Code の会話の git など、使っているプロセスがあれば上げずに ⚠ で並べるので、閉じてから `dotfiles apply --steps bootstrap`。SSH の会話では上げない。`win/README.md` の「古い Git と gh を上げる (-Upgrade)」)。`vs-buildtools`・`rustup` は `dotfiles apply` が揃えない: bootstrap の `-Check` が版のずれを ⚠ で出すので、`win/README.md` の「版のずれを手で揃える」の手順 (名指しの `winget upgrade --id <ID> --exact --version <版> --include-pinned`。`--include-pinned` が無いと bootstrap が足した pin に止められる) で手で揃える。`pwsh` は版を揃えない (入れ方を問わず 7.6.0 より古くなければよい。普段のアカウントが管理者でない PC は MSIX でない PowerShell 7 も要る。上げた版は、PowerShell 7 の入っていない Windows に bootstrap が入れる版で、管理者の PC は MSIX、管理者でない PC は MSI で入る) |

- winget の portable の道具 (`ntn`・`ghq`・`fzf`・`starship`・`mise`。共通の枠 `win/winget/WingetPortable.ps1`) は、
  昇格していない端末 (デスクトップの普通の PowerShell か、そこから開いた WSL) で流す。winget 1.30 は昇格した会話からの user スコープの portable を
  `0x8A15007D` で断り、枠の道具は winget を打たずに「昇格した PowerShell では winget が <道具> を入れない」と ⚠ で止まる (`win/README.md` の
  「winget の portable の道具」)。版は今までどおり各 `Install-*.ps1` の `-Version` の既定値に書く (`$packageId` の行も残す)
- 設定グループ・道具の switch でその名前を入れないマシン (Windows のホストの値の `[tools]` の `windowsNtn`・`windowsClaudeCode`・`windowsHerdr`・
  `windowsTailscale` が off。herdr-app・herdr-core は `windowsHerdr` (名前は Windows の herdr の TUI をやめる前のまま)。既定は `win/runner/groups.json`
  で、グループ minimum では、どれも足さなければ off) では、runner はその名前を確かめも揃えもしない (`win/README.md` の「ホストの値」)

## 対象の外

- WSL・Linux の側の固定 (`nix/pkgs/ntn` の版・`nix/flake.lock`) は SKILL.md の「上げ方」のほかの行。mise のグローバルの道具は
  「反映」
- type-clipboard (自作のアプリ。公開からの猶予を置かず、Release を出す流れで上げる。`win/README.md` の「type-clipboard の新しい版を
  出したとき」) と PowerToys (版を固定しない)
- op-reason (`win/op-reason/Install-OpReason.ps1`。自作のアプリ。WSL の `nix/pkgs/op-reason` と同じ版を同じ PR で、Release を出す
  流れで上げる。`nix/README.md` の「op-reason の新しい版を出したとき」)
- ask-reason (`win/ask-reason/Install-AskReason.ps1`。自作のアプリ。WSL の `nix/pkgs/ask-reason` と同じ版を同じ PR で、Release を出す
  流れで上げる。`nix/README.md` の「ask-reason の新しい版を出したとき」)
- link-picker (`win/link-picker/Install-LinkPicker.ps1`。自作のアプリ。公開からの猶予を置かず、Release を出す流れで上げる。`win/README.md` の
  「link-picker の新しい版を出したとき」)
- pJPD (`win/pjpd/Install-Pjpd.ps1`。自作のアプリ。公開からの猶予を置かず、Release を出す流れで上げる。`win/README.md` の
  「pJPD の新しい版を出したとき」)
- winget 自身 (`win/winget/Install-WinGet.ps1`。固定した版は下限で、新しい版を追いかけない。上げるのは道具が新しい winget を前提に
  するとき・直したい不具合があるときだけ。`win/README.md` の「winget の固定した版を上げる」)
- 週 1 回の CI (`winget-versions` の猶予 30 日・`herdr-app-installers` の猶予 7 日・`codex-version` の猶予 7 日・`claude-code-version` の猶予 7 日) は、これと別に今までどおり
  知らせる。見送りの一覧はどれにも効く
