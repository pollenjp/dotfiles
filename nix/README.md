# nix (home-manager)

dotfiles を Nix home-manager で宣言的に管理するためのディレクトリ。

設定ファイルの実体は `nix/files/` にある。repo 直下にあった旧経路 (`main.bash setup`) から
複製して始めたもので、旧経路は [ADR 013](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/013_remove_legacy_tree_20261007T015646JST/README.md)
で削除した。以下で「移植元」「複製元」として挙げる旧経路のファイルは、git の履歴
(`git show 4a54c96:shell/250_alias.sh` など) で読める。

各ファイルの役割はここに写さず、そのファイルの先頭のコメントにだけ書く (テストは「## 確かめること」。
[後述](#テスト))。ディレクトリを辿れば分かるファイルの一覧も置かない。ファイルや option を足すたびに
直す所が増え、書き漏れるため。

## 対象範囲

| 対象 | 管理者 |
| --- | --- |
| dotfile 配置 | Nix home-manager |
| グローバルな CLI ツール | Nix home-manager |
| 言語ランタイム (node / go) | mise (プロジェクト毎の切替が必要なため) |
| プロジェクト毎のツール固定 | mise (`mise.toml`) |

対象 OS は **Linux / macOS / WSL**。Windows 側のアプリと設定は Windows の runner が配る
（[後述](#windows-側のファイルを配る)）。Git Bash (MINGW/MSYS) の設定は管理しない。

対象シェルは **bash / fish**。zsh は Nix 管理の対象外。

## Semantic Versioning と最小バージョン検査 (`VERSION` / `minVersion`)

dotfiles はリポジトリ直下の `VERSION` と `nix/lib/version.nix` (`nix eval --raw path:./nix#lib.version`) で Semantic Versioning (`v1.0.0`〜) を管理している。

- 版の確認: `~/dotfiles/setup --version` (`dotfiles v1.0.0`)
- 変更履歴と移行手順: リポジトリ直下の `CHANGELOG.md` および `migrations/<YYYYMMDD>-<slug>.md`（[形式と運用](../migrations/README.md)）
- 適用済み状態の記録: `setup.sh --update` / `--new-machine` 完走時（`--dry-run`・`--steps`・失敗時を除く）に `~/.local/state/dotfiles/applied.json` へ適用済みの `version`・`commit`・`updated_at` を原子的に記録する（既存の `applied_migrations` は保持）。`/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single` は純 Go CLI `tools/dotfiles-migrations` (`plan` / `mark`) で差分を照合し、`pre-apply` / `post-apply` の migration を処理する
- 整合検査: `.github/workflows/nix.yml` の `lint` ジョブが `VERSION`・`nix/lib/version.nix`・`CHANGELOG.md`・`.github/release-artifacts.json`・`migrations/` の一致と構文を常時検証する (`nix/` が flake root のため pure eval では `../VERSION` を直接読めず、`nix/lib/version.nix` に写しを持つ)。
- ホスト定義の最小バージョン検査: `mkHome` の引数に `minVersion = "1.0.0";` (または `modules` で `dotfiles.minVersion = "1.0.0";`) を書ける。`mkHome` は未知引数や `modules` の評価より **先に** `nix/lib/version.nix` と比較し、不足していれば `~/dotfiles/setup --self-update --update` を案内して停止する。
- 公式 Release (`v*`) とバイナリ配布の統合 (2 層 Release・`.github/release-artifacts.json`・新規バイナリ配布の追加手順) は [`win/README.md`](../win/README.md#semantic-versioning2-層-release新規バイナリ配布の追加) を参照。

## 置き場所

パスは 2 つある。**リポジトリ本体は ghq が決める場所に置き、日々の操作は
`~/dotfiles` から行う。**

| パス | 中身 | git |
| --- | --- | --- |
| `~/ghq/github.com/pollenjp/dotfiles` | リポジトリ本体 | 管理下 |
| `~/dotfiles` | ローカル専用の flake と `setup` への symlink | **管理外** |
| `~/ghq/github.com/pollenjp/dotfiles-private` | private な片割れ（ssh の接続先・辞書・登録した PC のホスト `nix/hosts/`。`setup` が取る） | 管理下（private） |

本体を ghq 配下に置くのは、`cdrepo` など ghq 前提の仕組みと置き場所を揃え、
他のリポジトリと同じ規則で辿れるようにするため。一方で日々叩くパスは短く
固定したいので、`~/dotfiles` を「常にここから実行する入口」として別に用意する。

### 最初の clone

**この時点では `ghq` はまだ無い。** `ghq` は Nix が入れるもの (`home/modules/packages.nix`)
なので、初回は `$(ghq root)` も `ghq get` も使えない。既定のパスへ `git clone` で置く。

```sh
mkdir -p ~/ghq/github.com/pollenjp

# https (初回はこちら。SSH 鍵 (1Password) の設定もまだのことが多いため)
git clone https://github.com/pollenjp/dotfiles.git ~/ghq/github.com/pollenjp/dotfiles

# SSH 鍵が既に使えるなら
git clone git@github.com:pollenjp/dotfiles.git ~/ghq/github.com/pollenjp/dotfiles
```

2 台目以降 (`ghq` が入っている環境) なら `ghq get` でも同じ場所に置ける。

```sh
ghq get https://github.com/pollenjp/dotfiles.git
ghq get git@github.com:pollenjp/dotfiles.git
```

> このドキュメントは `ghq root` の既定値 `~/ghq` を直接書いている。
> `GHQ_ROOT` や `git config ghq.root` で変えている場合はそのパスに読み替えること。
> スクリプト側は `ghq` → `GHQ_ROOT` → `git config ghq.root` → `~/ghq` の順で
> 自動判定するので、変えていても正しく動く。

### `~/dotfiles` を用意する

```sh
~/ghq/github.com/pollenjp/dotfiles/nix/scripts/setup-local-flake.sh
```

冪等。次の 2 つを置く（既にあるものは触らない）。

```
~/dotfiles/
├── flake.nix   本体と dotfiles-private の nix/ を input として取り込み、homeConfigurations を再輸出する
├── flake.lock  nix が生成する
└── setup -> .../nix/scripts/setup.sh
```

dotfiles-private の `nix/` は、この PC を登録したホストを読むための 2 つ目の `path:` の入力（[後述](#dotfiles-private-に登録したホスト)）。
clone の `nix/` がまだ無いマシンでは、本体の空の stub（`nix/private-stub`）を指す。

以後はここから実行する。

```sh
~/dotfiles/setup                                  # メニュー
~/dotfiles/setup --update                         # 既存マシンの更新
home-manager switch --flake ~/dotfiles#<ホスト>
```

> パスが違うと `setup-local-flake.sh` は止まる。意図して別の場所に置くなら
> `DOTFILES_ALLOW_ANY_PATH=1` を、`~/dotfiles` 以外に置くなら
> `DOTFILES_LOCAL_DIR` を指定する。

> ⚠️ **旧経路 `main.bash setup` を使っていたマシンでは `~/dotfiles` がリポジトリ本体になっている。**
> 先に本体を ghq 配下へ移すこと。`setup-local-flake.sh` は `~/dotfiles` が git 作業ツリーだと
> 何もせず止まるので、取り違えて壊すことはない。
>
> ```sh
> mkdir -p ~/ghq/github.com/pollenjp
> mv ~/dotfiles ~/ghq/github.com/pollenjp/dotfiles
> ```
>
> 旧経路が配置した設定ファイルは `~/dotfiles/...` を直接参照しているため、移動すると
> 旧経路側は壊れる。Nix 経路へ切り替えるマシンでのみ行うこと（手順 2 の
> `preflight-unlink.sh` で symlink を外すのが前提）。

`~/dotfiles/flake.nix` は git 管理外なので、**このマシンにだけ要るホスト**（`tmp` など。dotfiles-private を読めない PC の
値を書く）を書く場所にもなる（[後述](#登録簿に載せずにマシンを足す)）。足さなくても、入口を 1 つに揃えるために常に置く。

WSL の PC で雛形を描くと（初回・`--force`・`--initial`）、`tmp` の例（コメント）の `windowsUserName` に、この PC の Windows の
ユーザー名が入る（[後述](#足したホストに書く値)）。初回と `--force` では、引けなくても止めずに作り物の名前のまま書き、そのことを
1 行出す（`--initial` は今までどおり、引けなければ書かずに止まる）。

SSH 鍵 (1Password) も gh のログインもまだの新しい WSL の PC は、`--initial` を付けて初期用のホスト `initial` も書く
（Windows のユーザー名は自動で引く。[後述](#新しい-wsl-の-pc)）。

## Nix のインストール

```sh
# 推奨: Determinate Systems 版 (flakes が最初から有効)
curl -fsSL https://install.determinate.systems/nix | sh -s -- install

# 公式版を使う場合は experimental-features を自分で有効化する
sh <(curl -L https://nixos.org/nix/install) --daemon
mkdir -p ~/.config/nix
printf 'experimental-features = nix-command flakes\n' >> ~/.config/nix/nix.conf
```

systemd の無いコンテナでは `--daemon` が失敗するので `--no-daemon` を使う。
root で single-user install する場合は `/etc/nix/nix.conf` に `build-users-group =` (空) が必要。

## 更新

「更新」には別の軸が 3 つある。混ぜると分からなくなるので分けて扱う。

| 何が古くなるか | 何をする | 誰が |
| --- | --- | --- |
| 本体の checkout（`setup.sh` と各モジュール） | `git pull` | `~/dotfiles/setup --self-update`（[後述](#本体を最新にする---self-update)） |
| skill などの clone（dotfiles-private・agent-skills-private・agent-skills） | `git fetch` と fast-forward（agent-skills は無ければ clone） | `~/dotfiles/setup --self-update` が本体に続けて（[後述](#clone-も進める)）。配る手順の `--update` も取る |
| `nix/flake.lock`（nixpkgs / home-manager のバージョン） | `flake-lock-age.sh update` | `~/dotfiles/setup --flake-update`（[後述](#依存-flakelock-の更新)）か手で実行 |
| 公開の skill 置き場 agent-skills の配った写し | clone から配り直す | `~/dotfiles/setup --update` の手順 `bootstrap-agent-skills`（[後述](#公開の-skill-置き場-agent-skills)） |
| `~/dotfiles/flake.lock` | `nix flake update` | `setup.sh` が `switch` の前に張り直す（[後述](#ローカル-flake-の-lock-も張り直す)。本体を編集しただけでも要る） |

**`~/dotfiles/setup` は本体の `setup.sh` への symlink なので、それ自体が古くなることはない。**
古くなるのは symlink の先、つまり本体の checkout。

### 本体を最新にする (`--self-update`)

```sh
~/dotfiles/setup --self-update                 # fetch -> fast-forward -> 新しい自分で続行 (既定で origin/dist/ready を追う)
~/dotfiles/setup --self-update-only            # 本体と clone の更新だけを行って終了 (非対話でも動く)
~/dotfiles/setup --self-update --update        # 最新にしてから home-manager switch
~/dotfiles/setup --self-update --main --update # origin/main 先端を追ってから home-manager switch
```

メニューからは `u`。`--self-update` を付けない限り git は触らない。

`main` ブランチ (upstream が `origin/main`) にいるときは、全 OS (Linux / WSL / macOS / Windows) で Windows バイナリ公開済みの同じ commit に揃えるため、
既定で CI (`.github/workflows/dist-ready.yml`) が前進させる **`origin/dist/ready`** へ fast-forward する (`--main` を付けると従来どおり `origin/main` 先端を追う。
リモートに `dist/ready` が無い場合は自動で `origin/main` へフォールバックし、ローカル `main` が `origin/dist/ready` より先行しているだけなら警告にせず「最新」として続ける。
`main` 以外の作業ブランチでは従来どおり `@{upstream}` を追う。経緯は dotfiles-private の ADR 188)。

`git pull` は**実行中の `setup.sh` 自身を置き換える**。bash はスクリプトを読み進めながら
実行するので、書き換え方によって次の 2 通りになる（bash 5.2 で実測）。

| 書き換え方 | 実行中のプロセスが見る内容 |
| --- | --- |
| 同じ inode を上書き（`cat > file`） | 途中から新しい内容を読む（挙動が混ざる） |
| unlink + 新規作成（`git checkout` / `merge`） | 古い内容を読み続ける |

git は後者なので壊れはしないが、**古いロジックで最後まで走る**。更新後の
`bootstrap-*.sh` や登録簿を古いオーケストレータが呼ぶ形になるので、更新できたら
`exec` で自分を張り替え、続きは新しい `setup.sh` に任せる。対象ホストや退避の設定は
引き継がれる。更新で `setup.sh` 自体が移動していて `exec` できないときは、
古いまま続けずに止める。

本体は**開発対象でもある**（`path:` を選んだのは commit せずに試せるから）ので、
次の場合は警告だけ出して何もしない。手順の実行自体は続ける（オフラインでも
setup は使えるべきなので、`fetch` の失敗も止める理由にしない）。

| 状況 | 理由 |
| --- | --- |
| 未 commit の変更がある | 作業中の変更を巻き込みたくない |
| detached HEAD / upstream 無し | どこへ進めるべきか決められない |
| fast-forward できない | rebase か merge かの判断はしない |

`dotfiles.agents.gitViaGh.enable` のマシンでは、origin が GitHub の ssh の URL（`git@github.com:…`）なら、
この `fetch` も gh の資格情報で先に試し、だめなら ssh で取り直す（[setup の取得も gh で先に試す](#setup-の取得も-gh-で先に試す)）。
https で clone した本体は、今までどおり `git` で取る。

メニューのヘッダには「本体が N commit 遅れ」を出す。ただし**起動時に `fetch` はしない**
（毎回ネットワークへ出たくない）ので、最後に `fetch` した時点の話になる。

`flake.lock` の更新は `--self-update` では扱わない。別軸なので `--flake-update`（下記）で分けている。
`git pull` は未 commit の変更があると止まるので、**両方やるなら pull が先**
（`--self-update` は手順の実行より前に走るため、`--self-update --flake-update` の順序は勝手に合う）。

#### clone も進める

`--self-update` は本体に続けて、skill などの clone も同じ扱いで取る・進める（Windows の `dotfiles --self-update` と揃える）。
本体を更新できたときは `exec` した先の新しい `setup.sh` が流すので、この処理より前の本体からでも、1 回目の `--self-update` から効く。
取り方は配る手順の取得の部分そのもの（各 bootstrap を `--fetch-only` などで呼ぶ）で、`--update` の手順が後でもう一度取っても、
進めたあとなので何も変わらない。

| clone | 無いとき | あるとき | 見ないホスト |
| --- | --- | --- | --- |
| dotfiles-private | 何もしない（`--update` の `bootstrap-dotfiles-private` が clone する） | `bootstrap-dotfiles-private.sh` で fetch して fast-forward（gitViaGh のマシンは gh の資格情報で先に試す） | — |
| agent-skills-private（旧 claude-skills） | 何もしない（private な skill を使わないホスト） | `bootstrap-claude-skills.sh --fetch-only` で fetch して fast-forward（同上） | `privateSkills` が off |
| agent-skills | `bootstrap-agent-skills.sh --fetch-only` が資格情報なしの HTTPS で clone する | 同じく HTTPS で fetch して fast-forward | `claude`・`agy`・`codex` がどれも off |

- 未 commit の変更・upstream 無し（detached も）・fast-forward できない clone は触らずに警告し、取れなくても（オフライン）止めない。
  警告は最後のまとめに `[clone の更新]` で載る（`[本体の更新]` とは別）。`--dry-run` では流すコマンドを出すだけ
- **配るのは今までどおり `--update`**（手順 `bootstrap-agent-skills`・`bootstrap-claude-skills` など）。配った `SKILL.md` は写しで、
  `scripts/`・`assets/` は clone を指す（`@SKILL_DIR@`）ので、clone だけ進めると、配り直すまでは古い `SKILL.md` と新しい script が組になる。
  そのため、配る手順を流さない実行（`--self-update` だけ・`--steps switch` など）では、残りの手作業で `--update` を知らせる。
  ふだんは `--self-update --update` で両方を 1 回に流す
- 配る手順だけを、取得なしで流し直すなら `--no-pull` を付けて script を直に呼ぶ（`./nix/scripts/bootstrap-agent-skills.sh --no-pull`）

Windows の clone（dotfiles・dotfiles-private・agent-skills-private（無ければ claude-skills）・agent-skills）は、PowerShell の `dotfiles --self-update`
が同じ扱いで進める（[`win/README.md`「clone を進める」](../win/README.md#clone-を進める-dotfiles---self-update)）。

### 依存 (flake.lock) の更新

```sh
~/dotfiles/setup --flake-update --update   # 更新してから switch
~/dotfiles/setup --steps flake-update      # 更新だけ

# setup を通さないなら (同じことをする)
~/ghq/github.com/pollenjp/dotfiles/nix/scripts/flake-lock-age.sh update
```

**素の `nix flake update` は使わない。** あれは追跡先の先端を取るので、下の
[遅延](#新しすぎる-revision-を-pin-しない-minimumreleaseage-相当)が黙って外れる。

メニューからは `f`。`flake.lock を更新` という手順が `switch` の直前に入る
（`u` と違ってその場では実行しない。手順表に載っているので `--dry-run` と結果一覧に乗る）。
重くて壊れうる操作なので**プリセットには入れていない**。`--update` は指定しない限り lock を触らない。

nixpkgs / home-manager を上げるには**本体の `nix/flake.lock`** を更新する。`~/dotfiles` 側だけ
更新しても何も上がらない（`nix flake update --flake ~/dotfiles` は `dotfiles` という `path:` 入力を
張り直すだけで、pin は `dotfiles` ノード経由で本体の lock から来る）。

追跡されているファイルを書き換えるのでリポジトリは dirty になる。
**動作を確認したら commit すること**（未 commit のままだと `u` / `--self-update` が本体を更新しない）。
dirty でも switch には新しい lock が入る（`path:` はディレクトリを複製し、
`git+file:` は作業ツリーの内容を見るため）。

> `nix flake update` に `#<ホスト>` は付けられない。`--flake` は flake ref だけを取る。
>
> ```
> error: unexpected fragment 'pollenjp@x86_64-linux' in flake reference '~/dotfiles#pollenjp@x86_64-linux'
> ```

Linux の Codex CLI（`dotfiles.codex.enable` のホストに入る `nix/pkgs/codex`）は nixpkgs の `codex` でないので、nixpkgs を上げても版は
替わらない（版は `nix/pkgs/codex/releases.json` で、Windows と一緒に上げる。上げたら、新しい版で使えるモデルを確かめ、
agent-selector の選択肢と既定を直すかを決める（「[モデルの選択肢と既定を直す](#モデルの選択肢と既定を直す)」））。

#### 新しすぎる revision を pin しない (minimumReleaseAge 相当)

上げ先は追跡先の**先端ではなく、公開から猶予の日数 (既定 7 日) 以上経った revision**。
出たばかりのものを掴まないための遅延で、npm / pnpm の `minimumReleaseAge` に相当する。
決めているのは [`scripts/flake-lock-age.sh`](./scripts/flake-lock-age.sh)。日数と、期間付きの例外は
[`release-age.nix`](./release-age.nix) に書く（[後述](#猶予の日数と例外-release-agenix)）。

```sh
./nix/scripts/flake-lock-age.sh resolve   # 選ぶ revision を見るだけ
./nix/scripts/flake-lock-age.sh update    # その revision へ更新し、入る閉包をスキャン
./nix/scripts/flake-lock-age.sh check     # 今の flake.lock を検査 (CI が回している)
```

**`update` は lock を書いたあと、その lock で実際に入る閉包のスキャン
（[後述](#閉包のスキャンと-pin先端の差分-遅延の補完)）を自動で差し込む。**
lock を作る・上げる入口はここしか無いので、「新しい pin を初めて実行する前に
必ず照合が挟まる」ようにしてある。whitelist のある flake（本体の `nix/` など）
ではゲートとして働き、新規 findings があると失敗する（lock 自体は更新済み）。
whitelist の無い flake（初回の lock など）では表示だけ。`--no-scan` で飛ばせる。

`update` は `nix flake update` を、`flake.nix` と `flake.lock` だけを写した一時ディレクトリで打ち、出来た
`flake.lock` を戻す（`nix flake update` が読むのはこの 2 つだけ）。flake のディレクトリを素のパスで渡すと、
git の repo の中では nix が repo 全体（追跡しているファイル。commit していない変更も）を `/nix/store` へ写し、
作業ツリーが変わるたびに写しが増えるため。相対パスの input（`path:./x` など）を持つ flake だけは、写した先から
辿れないのでその場で update する。新しく作った lock は、git の作業ツリーの中なら `git add --intent-to-add` する
（nix がその場で作るときと同じ。追跡していない lock は素のパスで読む nix に見えず、先端で作り直される）。

`flake.lock` がまだ無い flake でも `resolve` / `update` は通る（input の一覧を
`flake.nix` の `inputs` から読む）。**flake を新しく足したときの 1 本目の lock も
`update` で作ること。** 先に `nix flake lock` を打つと一度先端へ pin されるので、
遅延が最初から外れた lock を commit することになる（`check` も落ちる）。

ディレクトリを省くと `nix/` が対象。flake が複数あるリポジトリでは並べて渡す（CI の `lock-age` はこの形で回している。今の dotfiles の
flake は本体だけで、図の skill（`pjp-d3js`・`pjp-drawio`・`pjp-plantuml`）の flake は skill と一緒に public な agent-skills へ移し、
そちらの CI が見る）。

```sh
./nix/scripts/flake-lock-age.sh check ./nix
```

この道具は dotfiles 専用ではない。**他のリポジトリからも同じものを呼べる**ように
flake の app として出している（`flake.nix` の `apps.<system>.flake-lock-age`）。

```sh
nix run 'github:pollenjp/dotfiles?dir=nix#flake-lock-age' -- check
```

引数を省いたときの対象は、チェックアウトから直接叩けば `nix/`、`nix run` で
呼べばカレントディレクトリ。他リポジトリへの入れ方は `pjp-dep-tools` skill の
`references/lock-age.md`。他リポジトリの猶予の日数と例外は、その flake の隣の `release-age.nix` に書ける
（[後述](#ほかのリポジトリの猶予と例外)）。

Nix にはパッケージ単位のバージョン解決が無い。入るものは `flake.lock` が指す
nixpkgs ツリー 1 点で決まるので、**「新しすぎるパッケージを避ける」は「新しすぎる
revision を pin しない」と同義**になる。日数の下限はここでしか表現できない。

対象は root の直下 input **すべて**。片方だけ遅らせても、もう片方が先端に張り付いたままに
なる。測り方は input ごとに違い、script が `flake.lock` を読んで判別する。

| input | 何の時刻で測るか | なぜ |
| --- | --- | --- |
| `nixpkgs`（`nixpkgs-unstable` を追うもの） | `releases.nixos.org` のチャンネル公開時刻（`Last-Modified`） | 各公開は Hydra を通った commit なので binary cache が揃っている。master の任意の commit を日付だけで選ぶとほぼ全部ソースビルドになる |
| その他の GitHub input（`home-manager` など） | 追跡先の commit 時刻（GitHub API の `until=`） | これらにはチャンネルが無い |
| `follows` / `path:` などの input | 対象外 | 自分の revision を持たない |

普段の日数は `release-age.nix` の `minimumReleaseAgeDays`。その場だけ変えるなら `--min-age-days N` か
`FLAKE_MIN_RELEASE_AGE_DAYS`（`setup.sh` 経由のときは `DOTFILES_MIN_RELEASE_AGE_DAYS`。一族の名前を保つため、
あちらが橋渡しする）。効く順は `--min-age-days` > 環境変数 > `release-age.nix` > 7 で、どれが効いたかは
`==> ./nix (下限 7 日。設定 release-age.nix (flake の隣))` の行に出る（日数を替えたときは
`(下限 0 日。--min-age-days。設定 release-age.nix (flake の隣))` のように、日数の出どころと設定を並べる）。

```sh
./nix/scripts/flake-lock-age.sh --min-age-days 14 update
./nix/scripts/flake-lock-age.sh --min-age-days 0  update  # 遅延なし = 先端
DOTFILES_MIN_RELEASE_AGE_DAYS=0 ~/dotfiles/setup --steps flake-update
```

設定は flake ごとに次の順で探し、最初に見つかった 1 つだけを読む
（[ADR 037](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/037_release_age_beside_flake_20261027T001056JST/README.md)）。

| 順 | 設定 | 見出しの行 |
| --- | --- | --- |
| 1 | `--config FILE`（渡した全部の flake に効く） | `設定 <FILE> (--config)` |
| 2 | 対象の flake の隣の `release-age.nix`（dotfiles の `nix/` なら `nix/release-age.nix`。他のリポジトリはここに書く。`nix run` で呼んでも読む） | `設定 release-age.nix (flake の隣)` |
| 3 | script の隣の `../release-age.nix`（チェックアウトから叩いたときの dotfiles の `nix/release-age.nix`。隣に設定の無い skill の flake などは、これを借りる） | `設定 <パス> (script の隣)` |
| 4 | どれも無い（7 日で、例外は無い） | `設定なし` |

**遅延を伸ばすほど、既知 CVE が未修正のまま残る期間も伸びる**（ブラウザ / curl /
openssl のような日常的に踏むものはこちら側のリスクが大きい）。7 日はその折り返し点として
選んだ既定値で、長くすれば安全になるという種類の数字ではない。

##### 遅延が外れたことに気付く仕組み

`flake.nix` は `nixpkgs-unstable` を追ったままで、遅延は **`flake.lock` の pin にしか
現れない**。つまり素で `nix flake update` を叩けば黙って先端に飛ぶ。そのための番人が
CI の `lock-age` ジョブ（`flake-lock-age.sh check`）で、下限より新しい pin があると落ちる。

> ⚠️ **flake を足したら `lock-age` ジョブの並びにも足すこと。** 対象はディレクトリの
> 列挙なので、足し忘れるとその flake だけ黙って検査から漏れる。

判定に使う `flake.lock` の `lastModified` は **commit 時刻**でチャンネル公開時刻ではないので、
Hydra の遅れ（実測 1〜2 日）の分だけ判定は緩い側に出る。先端への事故を捕まえる用途には足りる。

##### 猶予の日数と例外 (`release-age.nix`)

セキュリティパッチが猶予より新しい側にしか無いときは、理由を書いた**期間付きの例外**を
[`release-age.nix`](./release-age.nix) に足す（[ADR 032](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/032_nixpkgs_release_age_exceptions_20261024T140555JST/README.md)・
[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-10-24-nixpkgs-release-age-exceptions-design.md)）。例外は dotfiles 全体（登録した全 PC と CI）に効く
（他のリポジトリは、その flake の隣に書く。[後述](#ほかのリポジトリの猶予と例外)）。
`date` は「その時までの公開を使う」と読み、2 つの書き方がある
（[ADR 038](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/038_release_age_timestamp_20261027T084524JST/README.md)）。

| `date` の書き方 | どこまでの公開を使うか |
| --- | --- |
| `"2026-10-23"`（`YYYY-MM-DD`） | その日（Asia/Tokyo）の終わり（23:59:59 +09:00）まで |
| `"2026-10-23T18:20:00+09:00"`・`"2026-10-23T09:20:00Z"`（時差を書いた RFC 3339 の timestamp。時差は `Z`・`+HH:MM`・`-HH:MM`） | その時刻まで。時差の無い timestamp（`"2026-10-23T18:20:00"`）は、どちらの時間か決まらないので止まる |

`flake-lock-age.sh` の `resolve`・`update` は公開の時刻を `公開 2026-10-23 18:20:00 JST (09:20:00 UTC)` の形で出す
（UTC の日付が違えば `公開 2026-10-24 02:00:00 JST (2026-10-23 17:00:00 UTC)` のように日付から）。JST の日付か、時刻に `+09:00` を付けたものを、そのまま
`date` に写せる。`check` が出すのは `commit …` の時刻（lock の `lastModified`。公開より前）なので、写す元にしない。

| 例外 | 欄 | 何をするか |
| --- | --- | --- |
| 全体 | `exceptions.all`: `date`・`reason` | `flake-lock-age.sh` が `nixpkgs` を `date` までの公開から選ぶ（猶予より新しいときだけ。`home-manager` などほかの input は猶予のまま）。`check` も `date` までの pin を通す |
| 一部 (nixpkgs から) | `exceptions.fromNixpkgs`: `packages`・`date`・`reason` | `packages` だけを input の `nixpkgs-exceptions`（`date` までの公開）から取る。ほかは普段の pin のまま |
| 一部 (upstream から) | `exceptions.fromUpstream`: `package`・`version`・`reason` | `package` を upstream の配布物から取る（nixpkgs のどの公開にも修正版がまだ無いとき）。中身は `pkgs/upstream/<package>.nix` |

```nix
# nix/release-age.nix (例。値は作り物)
{
  minimumReleaseAgeDays = 7;
  exceptions = {
    all = [ { date = "2026-10-23"; reason = "CVE-…: openssl 3.x.y の修正が 2026-10-22 の公開に入った"; } ];
    fromNixpkgs = [ { packages = [ "foo" ]; date = "2026-10-23T18:20:00+09:00"; reason = "CVE-…: foo 1.2.3 の修正"; } ];
    fromUpstream = [ { package = "mise"; version = "2026.10.17"; reason = "CVE-…: nixpkgs#… を待つ間"; } ];
  };
}
```

足したあとの手順:

| 例外 | 手順 |
| --- | --- |
| 全体 | `./nix/scripts/flake-lock-age.sh update`（閉包のスキャンも挟まる）→ `nix/flake.lock` と `release-age.nix` を commit。CI の `lock-age` は例外の分だけ新しい pin を通す |
| 一部 (nixpkgs から) | `./nix/scripts/flake-lock-age.sh update --input nixpkgs-exceptions`（普段の pin は動かさない。全部を上げてよければ素の `update`）→ commit |
| 一部 (upstream から) | `pkgs/upstream/<package>.nix` を書く（release の配布物を `fetchurl` と sha256 で固定する。形は `pkgs/ntn/default.nix` と同じ）→ commit。`flake.lock` は変わらない |

- **一部の例外（nixpkgs から・upstream から）に書けるのは、ほかの package から使われないアプリだけ**で、top-level の名前
  （`pkgs.<名前>`）に限る。home の pkgs に overlay で当てるので、`programs.<名前>` や `home.packages` を書き換えずに
  差し替わる（mise なら `programs.mise` の既定の package）。ライブラリ（openssl・nss・cacert・`python3Packages.certifi`
  など）を差し替えると、依存側が組み直されて binary cache が外れ、新旧の pin の版が混ざる。これらは**全体**で扱う。
  flake の check（`release-age-state`）が、例外を当てた home と当てない home の `home.packages` の drvPath を比べ、
  差し替えた package をほかの package が使っていたら名前を出して落ちる
- `nixpkgs-exceptions` は、効いている一部 (nixpkgs から) の項目が無いあいだは `nixpkgs` と同じ revision にしておく
  （`flake-lock-age.sh` がそう選ぶ）。評価もそのあいだはこの input を読まないので、普段の道は重くならない
- 書き誤り（知らない欄・暦に無い日付・時差の無い timestamp・時刻や時差の誤り・空の `reason`・入れ子の名前・pkgs に無い名前・
  同じ package を 2 回・`pkgs/upstream/<package>.nix` が無い・その版と `version` が違う）は、home の評価で止まる（CI の `check`
  も落ちる）。`flake-lock-age.sh` も、どのリポジトリの設定でも、欄の形（知らない欄・型・無い欄・空の `reason`）と `date`（形・
  時差・時刻・暦・今日（Asia/Tokyo）より先の日付・今より先の timestamp）を確かめ、全部をまとめて出して、どの flake を選ぶ・
  確かめるより前に止まる（CI の `lock-age` も落ちる）。先の `date` を止めるのは、打ち間違いだと、その時まで猶予が外れたまま
  先端を取り続け、`check` も通ってしまうため
- `--input <名前>` を付けても、lock に無い github の input（flake.nix に足したばかりのもの）は一緒に選ぶ
  （`nix flake update` は lock に無い input を先端で足すため）

**消し時。** 例外は要らなくなると何もしなくなり、home の評価が `nixpkgs の例外 …` で始まる警告を出す。setup は switch の後に
[警告のまとめ](#途中の警告のまとめ)へ写し、CI の `check` ジョブは落とさずに annotation で出す。自動では消さないので、PR で消す
（消し忘れても害は無い）。判定は今日の日付ではなく pin の日時と package の版で決める（home-manager の評価は今日の日付を読めない）。

| 例外 | 何もしなくなる（消し時） |
| --- | --- |
| 全体・一部 (nixpkgs から) | 普段の pin（`nixpkgs`）の commit の日時が、`date`（日付ならその日の終わり、timestamp ならその時刻）を越えた（おおよそ `date` + 猶予の日数のあとの `update` で） |
| 一部 (nixpkgs から) で `nixpkgs-exceptions` がまだ普段の pin より新しくない | 「まだ何もしていない」と出る。`update --input nixpkgs-exceptions` で選び直す |
| 一部 (upstream から) | 普段の pin の nixpkgs のその package の版が、`version` 以上になった。その system の配布物が無いときも nixpkgs のままで、その旨が出る |

commit の日時は公開の日時より古い側に出るので、公開で選ぶ `update` より消し時の判定は少し遅れる（早めに言うことは無い）。

`flake-lock-age.sh` も、何もしなくなった全体の例外に `例外 (全体) <date>: 何もしない (猶予 N 日の方が新しい。消してよい)` の行を
出す（`resolve`・`update` と `check`。こちらは今日と猶予の日数で決める）。home の評価の無い他のリポジトリでは、これが消し時の
知らせになる。

##### ほかのリポジトリの猶予と例外

他のリポジトリ（`nix run` で `flake-lock-age` を呼ぶもの）も、**flake の隣（`flake.nix` と同じディレクトリ）に
`release-age.nix` を置けば**、猶予の日数と全体の例外を書ける（[ADR 037](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/037_release_age_beside_flake_20261027T001056JST/README.md)）。
`resolve`・`update`・`check` のどれも読むので、CI の手順（`nix run … -- check`）は変えなくてよい。例外が理由とともに
リポジトリに残り、`--min-age-days` を付けずに `update` を打っても、猶予の決まりで直しの前の版へ戻さない。

```nix
# <flake のディレクトリ>/release-age.nix (例。値は作り物)
{
  minimumReleaseAgeDays = 7; # 普段の猶予 (日)。書かなければ 7
  exceptions.all = [
    { date = "2026-10-23"; reason = "CVE-…: openssl 3.x.y の修正が 2026-10-23 の公開に入った"; }
  ];
}
```

- 書けるのは `minimumReleaseAgeDays` と `exceptions.all`。一部の例外（`fromNixpkgs`・`fromUpstream`）は dotfiles の home の
  overlay が input `nixpkgs-exceptions` と組んで当てる欄なので、その input の無い flake の設定に書くと `flake-lock-age` が
  止める（何もしないのに、効いているつもりの記録が残るため）
- `date` には、入れたい修正の入った公開を、`resolve`・`update` の `公開 … JST (… UTC)` の行から写す。JST の日付
  （`"2026-10-23"`。その日の終わりまで）か、時刻に時差を付けたもの（`"2026-10-23T18:20:00+09:00"`。その時刻まで）。足したら
  `update` で選び直し（ほかの github input は猶予どおりに選び直す）、`flake.lock` と `release-age.nix` を commit する
- 消し時は、おおよそ `date` + 猶予の日数のあと。`update`・`check`（CI の出力）に `例外 (全体) <date>: 何もしない (… 消してよい)`
  と出たら、PR で項目を消す
- 書き誤りは上と同じく `flake-lock-age` が止める。手順の細部（CI・新しいリポジトリへの入れ方）は `pjp-dep-tools` skill の
  `references/lock-age.md`

##### 遅延を外す

緊急の CVE 修正を先端から入れたいときは、まず[猶予の例外](#猶予の日数と例外-release-agenix)を考える（全体・一部を
日付で区切れて、CI の `lock-age` も通る）。それでも全体を先端へ上げるなら `--min-age-days 0` で `update` する。
その commit では CI の `lock-age` が落ちるが、**それは意図どおり**。通したいときは
`workflow_dispatch` の `min_release_age_days` に `0` を入れて再実行する。

mise で入れるもの（言語ランタイム・`agy`・`cursor-agent`・各 repo の `mise.toml` のツール）の遅延は別の口で、期間を区切って
緩められる（[遅延を期間付きで緩める](#遅延-minimum_release_age-を期間付きで緩める)）。

#### 閉包のスキャンと pin↔先端の差分 (遅延の補完)

上の遅延は「未発覚の侵害を誰かが先に踏む時間」を稼ぐ一方、**発覚済みの侵害
バージョンを下限日数のあいだ固定し続ける**というリスクを新しく作る。それを塞ぐ
道具が 2 つある（なぜこの組み合わせなのかは
[ADR 006](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/006_nix_closure_sbom_osv_scan_20260823T004634JST/README.md)）。

**[`closure-scan.sh`](./scripts/closure-scan.sh)** — 実際に入る閉包をビルドして
SBOM 化し、vulnxscan（OSV + Grype + vulnix）で照合する。サプライチェーン侵害の
advisory の主戦場が OSV / GHSA なので、NVD しか見ない vulnix は補助線の扱い。
CI の `closure-scan` ジョブが `push` (main)（PR では `ci:full` ラベル付与または `nix/flake.lock` 変更時のみ）に加えて**毎日の定期実行**でも回していて
（advisory は pin より後から出るため）、whitelist
（[`vulnxscan-whitelist.csv`](./vulnxscan-whitelist.csv)）に無い findings があると落ちる。

```sh
./nix/scripts/closure-scan.sh scan       # CI と同じ (whitelist に無い findings で非ゼロ)
./nix/scripts/closure-scan.sh report     # 表示するだけ (落ちない。whitelist は無くてもよい)
./nix/scripts/closure-scan.sh baseline   # 今の findings を whitelist へ追記して受け入れ
```

どれも照らしたあとに findings の表（whitelist に無いもの。受け入れたものは件数だけ）を出し、成果物の
`report.txt` に残す（CI は summary に貼る）。表は `vulns.csv` から作る（vulnxscan も表を出すが、版によって
stdout にも stderr のログにも出るので拾わない）。findings が 0 件なら「なし」と書く。

回るタイミングは 3 つ。

| いつ | 形 |
| --- | --- |
| `flake-lock-age.sh update` の完了時（自動） | whitelist があれば `scan`、無ければ `report`。**新しい pin を初めて実行する前に必ず照合が挟まる** |
| `push` (main) の CI（PR は `ci:full` ラベルまたは `nix/flake.lock` 変更時） | `scan`（ゲート） |
| 毎日の定期実行 | `scan`（pin 更新が無い期間も advisory の増分を照合） |

対象の属性は flake で変わる。dotfiles 本体は home 閉包
（`homeConfigurations.sandbox`）、それ以外の flake は `devShells.<system>.default`
（「これから実行するツール」は devShell に入っているものなので）。`--attr` で変えられる。

flake だけのディレクトリ（下にディレクトリを持たない）は `path:` で読む（git の repo の中でも、repo を
`/nix/store` へ写さない）。下にディレクトリを持つ flake（本体の `nix/`・skill のディレクトリ・repo の root）は
素のパスで読む（`path:` は git を見ずにディレクトリの中身を全部写すので、書き出しや `.git` まで写さないため）。

落ちたときの対応は 2 択。

1. **pin を動かして直るか見る** — `flake-lock-age.sh resolve / update`。修正が
   下限より新しい側にしか無いなら、[猶予の例外](#猶予の日数と例外-release-agenix)を足す（全体・一部）か
   [遅延を外す](#遅延を外す)判断まで含む
2. **意図して受け入れる** — `baseline` で whitelist へ追記し、comment に理由を
   書いてから commit する

whitelist は「安全と確認した」印ではなく**増分検知の基準線**。閉包には既知 CVE が
常に数十件あるので（導入時点で 67 件）、全 findings で落とすとゲートは初日から
赤いままになる。受け入れは git 管理の csv への追記なので、PR の diff がそのまま
監査線になる。

**[`closure-head-diff.sh`](./scripts/closure-head-diff.sh)** — pin と現在の
チャンネル先端の両方で閉包を組み、入るパッケージの版差分を出す。侵害の発覚後、
advisory より先に nixpkgs 側の対応（bump / revert / `knownVulnerabilities`）が
入ることがよくあるので、**pin を更新する PR で「動いたパッケージのうち見覚えの
無いものだけ nixpkgs のコミットログを見る」**ための材料になる。CI の `head-diff`
ジョブが `nix/flake.lock` の動いた PR で summary に貼る。版が動くこと自体は
日常なので、**差分があっても落とさない**。

```sh
./nix/scripts/closure-head-diff.sh
```

sbomnix（vulnxscan 同梱）が PATH に無ければ、script が**対象 flake の pin された
nixpkgs** から組む。スキャナ自身の版も同じ遅延ポリシーに従わせるための形。対象の
pin で組めなければ、次の順に退いて、最初に組めたもので照らす（[ADR 040](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/040_closure_scan_sbomnix_fallback_20261102T021114JST/README.md)）。

| 順 | 組む pin | 試すとき |
| --- | --- | --- |
| 1 | 対象 flake の pin | いつも |
| 2 | dotfiles の pin | 対象と違う pin のときだけ。チェックアウトから叩けば script の隣の `nix/flake.lock`、`nix run` の app なら app を組んだときの `nix/flake.lock` |
| 3 | 対象の `flake.lock` の git の履歴にある前の pin | first-parent（merge された pin）を新しい順に 3 つまで（読めない `flake.lock` も 1 つと数える）。dotfiles 自身のスキャン（CI・setup の `flake-update`）は 2 が対象と同じ pin になるので、ここで前の pin へ退く |

2 と 3 も遅延を守って入れた pin（今の pin と同じか古い）なので、どこから取っても
スキャナの遅延は守られる。nixpkgs で sbomnix の依存が壊れた pin（2026-10 の
typepy 2.0.0 で sqliteschema が組めなかった）でも、スキャンそのものを落とさない
ための退き先で、findings の判定は変わらない。

- 1 で組めず退いたら、警告を出す（stderr と setup の警告のまとめ。CI では annotation）
- どの sbomnix をどの pin から取ったかは、毎回成果物の `scanner.txt` に残る（CI は
  summary に貼る）。退いたなら、組めなかった pin とわけ（最初に組めなかった derivation か、
  2・3 の `flake.lock` を nix で読めなかったわけ）も
- CI の `closure-scan` は 3 のために履歴を全部取る（`fetch-depth: 0`）。浅い clone では
  前の pin をたどれない
- どれでも組めなければ、試した pin とわけを並べて止まる。組める版の sbomnix を PATH に
  置けば、それで照らす（PATH にあれば組まない）

dotfiles 本体の既定対象 `homeConfigurations.sandbox` は、パッケージ集合が
全ホスト共通（ホスト差は設定側にしか無い）なので x86_64-linux の代表として使う。
（図の skill の flake は agent-skills へ移したので、ここでは見ない。）**CI の定期スキャンは本体の閉包しか
見ていない**。

他のリポジトリからは flake の app として呼べる（`flake-lock-age` と同じ形）。

```sh
nix run 'github:pollenjp/dotfiles?dir=nix#closure-scan' -- report
```

#### ローカル flake の lock も張り直す

いまの nix（Determinate 3.21.9 / 2.34 で実測）は **`path:` 入力を narHash で厳密に lock する**。
`~/dotfiles/flake.lock` は本体（`nix/`）をその narHash で pin しているので、
**`nix/` の中身が 1 文字でも変われば**評価がここで落ちる。

```
error: NAR hash mismatch in input 'path:/home/pollenjp/ghq/.../nix?narHash=sha256-…'
       expected 'sha256-…' but got 'sha256-…'
```

落ちる条件は「本体を編集した」「`flake.lock` を更新した」「`git pull` した」の全部。
`nix flake lock` では直らない（同じエラーになる）。`nix flake update` だけが張り直す。
`path:` の先が git 作業ツリーの中かどうかは無関係。

**`setup.sh` は `switch` の前に自動で張り直す**（`sync_local_flake_lock`）。
判定は「実物の narHash が lock に入っているか」だけで、
**合っているときは何もしない**（変わっていないのに lock を触ると、触ったのか判らなくなる）。
`nix hash path` は本体のディレクトリで 0.07 秒程度なので毎回計算して構わない。
`path:` の入力は本体（`dotfiles`）と dotfiles-private の `nix/`（`dotfiles-private`。[前述](#dotfiles-private-に登録したホスト)）の
2 つで、合っていない入力だけをまとめて張り直す（dotfiles-private の `nix/` も、取得や手での編集で変わる）。

手でやるなら input 名を指定する。張り直すと本体の新しい pin も推移的に伝わる
（`Updated input 'dotfiles/nixpkgs'`）。

```sh
nix flake update dotfiles --flake ~/dotfiles
nix flake update dotfiles-private --flake ~/dotfiles   # dotfiles-private の nix/ を直した・取ったとき
```

> `nix flake update --flake ~/dotfiles`（input 名なし）でも直るが、`~/dotfiles/flake.nix` に
> 自分で足した input まで巻き込んで更新してしまう。`setup.sh` も input 名を指定する。

> **GitHub の tarball 取得が遮断された環境について**
>
> `github:` 形式の input は `codeload.github.com` からソースを取得する。
> ネットワークポリシーでこれが遮断されている環境 (git プロトコルのみ到達可能) では
> `flake.lock` の解決はできてもソース取得で 403 になる。
> その場合は `flake.nix` を変更せず input を差し替えて評価する:
>
> ```sh
> nix flake check \
>   --override-input nixpkgs "tarball+https://channels.nixos.org/nixpkgs-unstable/nixexprs.tar.xz" \
>   --override-input home-manager "git+https://github.com/nix-community/home-manager?shallow=1"
> ```

### Cargo.lock の既知の脆弱性 (osv-scanner)

dotfiles が build する Rust の道具は、どれも git が追う `Cargo.lock` に書いた版で作る（Windows の runner と runner の手順
`agent-selector`・`pjp-ghq-pull` は cargo の `--locked`、Linux の `pjp-ghq-pull` と `agent-selector` は Nix の `cargoLock.lockFile`）。crate の版は
公開から 7 日以上たったものに限る（cargo には猶予の設定が無い。[pjp-ghq-pull](#ghq-の-repo-をまとめて最新にする-pjp-ghq-pull)・
[`win/README.md`「runner を直すとき」](../win/README.md#runner-を直すとき)）ので、flake.lock と同じく、届け出の済んだ脆弱性のある版を
lock に持ち続けることがある。それを照らすのが [`check-cargo-lock-vulns.sh`](./scripts/check-cargo-lock-vulns.sh) で、git が追う
`Cargo.lock` の全部（今は `win/runner`・`nix/pkgs/agent-selector`・`nix/pkgs/pjp-ghq-pull`。足した lock も git に入れれば拾う）を
osv-scanner で OSV（RustSec と GitHub の advisory を含む）と照らす（dotfiles-private の ADR 097（`docs/adr/097_cargo_lock_osv_scan_*`））。

```sh
./nix/scripts/check-cargo-lock-vulns.sh   # CI と同じ (受け入れていない advisory があれば 1、照らせなければ 2)
```

| いつ | 何が照らす |
| --- | --- |
| `Cargo.lock`・`Cargo.toml`・受け入れ（`osv-scanner.toml`）・`nix/flake.lock` を変える PR と、main への push | CI の `cargo-lock-vulns`（[`.github/workflows/cargo-lock-vulns.yml`](../.github/workflows/cargo-lock-vulns.yml)）。落ちれば PR が赤くなる |
| 毎朝 6:17 (JST) | 同じ workflow の定期実行（advisory は lock より後から出る）。落ちた定期実行の通知は GitHub から届く |
| 月 1 回 | 依存の更新（`pjp-dep-update`）。git が追う lockfile を同じ osv-scanner で照らし、要対応だけを上げる |

- 受け入れていない advisory があれば、重大度を問わず落ちる（RustSec の advisory は CVSS を持たないものが多い。unsound・unmaintained の
  印のものも出る）
- osv-scanner は repo の flake が固定している nixpkgs のもの（2026-11 は 2.7.0）。スキャナの版も `flake.lock` の遅延に従う。PATH に無ければ、
  script が `nix shell --inputs-from ./nix nixpkgs#osv-scanner` で入り直す
- osv-scanner が落ちた（osv.dev に届かないなど）ときは 2 で落ちる。打ち直す
- 照らせるのは届け出の済んだ脆弱性だけ。届け出の無い悪い版（乗っ取られた crate・build script の悪さ）は、公開から 7 日の猶予・`Cargo.lock`
  の checksum・PR の lock の差分が受け持つ

#### 落ちたら

job の summary（手元では出力。`--out-dir` を渡せば `report.md` にも）に、照らした `Cargo.lock`・受け入れ・osv-scanner の表（OSV の URL・
crate・今の版・直した版 (Fixed Version)・どの `Cargo.lock` か (Source)）が出る。advisory ごとに、どちらかを PR にする。

1. **直した版へ上げる** — その `Cargo.lock` のディレクトリで、直した版のうち公開から 7 日以上たったものへ
   `cargo update -p <crate>@<今の版> --precise <直した版>` で上げる（公開日時は crates.io で見る。ほかの crate も動いたら、それも 7 日以上
   たった版か見る）。build と試験を流し、`Cargo.lock` の差分を PR にする。依存の更新の skill（「脆弱性のある依存だけ急いで上げて」）に
   任せてもよい

   | `Cargo.lock` | cargo を打つ所 | 確かめる |
   | --- | --- | --- |
   | `win/runner` | そのディレクトリの `cargo`（`rust-toolchain.toml` の版） | `cargo test --locked`（C のリンカが無ければ `nix shell --inputs-from ../../nix nixpkgs#gcc --command cargo test --locked`）。Windows は CI の `win-runner` |
   | `nix/pkgs/pjp-ghq-pull` | そのディレクトリで `nix develop ../..#pjp-ghq-pull --command cargo update …` | repo の root で `nix build --no-link -L './nix#checks.x86_64-linux.pjp-ghq-pull-test' './nix#checks.x86_64-linux.pjp-ghq-pull-lint'` |
   | `nix/pkgs/agent-selector` | そのディレクトリで `nix develop ../..#agent-selector --command cargo update …` | repo の root で `nix build --no-link -L './nix#checks.x86_64-linux.agent-selector-test' './nix#checks.x86_64-linux.agent-selector-lint' './nix#checks.x86_64-linux.agent-selector-history-test'`。Windows は CI の `win-runner` |

2. **直せないなら受け入れる** — 直した版が無い（unmaintained など）・直した版が猶予の内側にしか無い・直すと semver の major をまたいで
   手が要る、のどれかなら、その `Cargo.lock` と同じディレクトリの `osv-scanner.toml` に、理由と期限をつけて足して PR にする。受け入れるかは
   人が決める（依存の更新の skill も自分の判断では足さない）

```toml
# <Cargo.lock のディレクトリ>/osv-scanner.toml (例。値は作り物)
# ignoreUntil は今日 (UTC) から 90 日先まで。その日の 0 時 (UTC) から再び出て落ちる
[[IgnoredVulns]]
id = "RUSTSEC-2026-0000"
ignoreUntil = 2027-01-31
reason = "直した版が無い (unmaintained)。代わりの crate へ移すまで受け入れる"
```

- 書けるのは `[[IgnoredVulns]]` の表と、その中の `id`（引用符で囲んだ advisory の ID）・`ignoreUntil`（引用符の無い日付）・`reason`
  （引用符で囲んだ、空白だけでない文字列）を 1 つずつと、`#` の行と空行だけ（行末のコメントも書かない）。osv-scanner は `reason` と
  `ignoreUntil` が無くても読み（期限の無い受け入れになる）、読めない書き方のファイルは黙って捨てるので、script が osv-scanner に渡す前に
  書き方を確かめ、外れていれば照らさずに 2 で止める（`PackageOverrides` などほかの表も止める）
- osv-scanner は、照らす `Cargo.lock` と同じディレクトリの `osv-scanner.toml` だけを読む（`.osv-scanner.toml` も、ほかのディレクトリのものも
  読まない）。ほかの場所に置いたもの・git が追っていないもの（手元の osv-scanner は読むが、CI の checkout には無い）も止める
- 期限の日から、その advisory は再び出て落ちる。まだ直せないなら、理由と期限を書き直して PR にする。直したら項目を消す（項目が無くなれば
  ファイルも消す）。期限を過ぎた項目は落とさずに知らせる（CI では `::warning`）
- 依存の更新（`pjp-dep-update`）も同じ osv-scanner に lock を `-L` で渡すので、受け入れた advisory は定期の点検にも出ない

## 適用

### まとめて実行する

次節の手順表をそのまま実行するスクリプトがある。引数なしで起動するとメニューが出る。

```sh
~/dotfiles/setup            # 用意済みならこれ (symlink)
./nix/scripts/setup.sh      # 実体。~/dotfiles を用意する前はこちら
```

```
  対象ホスト: <user>@<hostname>  (dotfiles-private / h で変更)
  既存ファイル: 退避しない  (b で変更)

  ↑/↓ 移動   Enter 決定   h ホスト変更   b 退避   q 中止
  u 本体を更新   f 依存を更新 [ ] (flake.lock)

  ❯ 新しいマシン適用
    既存マシン更新
    カスタム
    終了
```

| 選択肢 | 実行される手順 |
| --- | --- |
| 新しいマシン適用 | 1 → 2 → 2.4 → 2.5 → 3 → 4 → 4.1 → 6 → 6.1 → 6.2 → 6.3 → 6.5 → 6.6 → 6.7 → 6.8 → 6.9 |
| 既存マシン更新 | 2.4 → 3 → 3.5 → 4 → 4.1 → 6 → 6.1 → 6.2 → 6.3 → 6.5 → 6.6 → 6.7 → 6.8 → 6.9 → 7.5 → 8（**冪等な手順は全部走る**。下記） |
| カスタム | 手順を 1 つずつチェックして選ぶ |

2.4 `private-fetch` は dotfiles-private を **switch の前に** 取る（clone があれば取得して fast-forward する。clone が無ければ何もせず、
switch のあとの `bootstrap-dotfiles-private` が clone する）。登録したホストの値を直して push したあと、`--update` 1 回でその値で
switch させるため（[後述](#dotfiles-private-に登録したホスト)）。取れなくても止めない。

「既存マシン更新」は `switch` に加えて `linger` と `bootstrap-*` と `wsl-mtu-guard`・`exe-exec-trace` を
毎回走らせる。どれも冪等（「既に同じなら何もしない」「既に在れば中身に触らない」）なので、
繰り返しても状態は変わらない。走らせないと、スクリプトを足したときや別マシンで変えたとき
（`claude-skills` など）にそのマシンだけ取り残され、取り込むには `--steps` に名前を
並べるしかなくなる。時間が気になるとき・一部だけ走らせたいときは「カスタム」か
`--steps` で選び直す。

7.5 `wsl-mtu-guard` と 8 `exe-exec-trace` は中で `sudo` を呼ぶが、呼ぶのは unit を入れる・入れ替える・消す・
止まっているのを起こすときだけで、揃っていれば（option が無効なマシンも）呼ばない。
`sudo` がパスワードを訊けないとき（パスワード無しで通らず、端末も無い。Claude の Bash
ツールから打ったときなど）は失敗にせず飛ばし、最後の「残りの手作業」がずれを知らせる
（[後述](#wsl-の-eth0-の-mtu-を上限まで下げ続ける)・[後述](#wsl-の-exe-の起動を常時記録する)）。
setup は失敗した手順で止まるので、7.5 を 8 より前に置いている（トレーサが起動に失敗しても、MTU の見張りは入れ替わる）。

3.5 `linger` も中で `sudo` を呼ぶが、呼ぶのは systemd の linger が有効でないときだけで、有効なら（option が無効なマシンも）呼ばない。
`sudo` がパスワードを訊けないときと、`sudo loginctl enable-linger` が落ちたときは、手順を止めずに飛ばし、最後の「残りの手作業」が
ずれを知らせる（bootstrap の前に走るので、止めると bootstrap が全部走らなくなるため。[後述](#ログアウトしても止めない-linger)）。

入っていないのは、冪等でないか更新時には有害な手順。

| 手順 | 入れていない理由 |
| --- | --- |
| 1 `nix-install` | 既にあれば飛ばすだけ。足しても何も起きない |
| 2 `preflight-unlink` | **home-manager 自身が張った symlink まで外す**（対象パスの symlink を無条件に unlink する）。旧 `main.bash` からの移行用 |
| 2.5 `local-flake` | `~/dotfiles/setup` を**実行元の checkout** へ張り直す（worktree から走らせると dangling で残る）。ghq の決めるパス外では `exit 1` になり後続まで止まる |
| 7 `chsh` | `sudo` が要る。README でも「必要なら」 |

操作は ↑/↓ で移動、Space で選択、**Enter で実行**、q で戻る/中止。
`h` で対象ホスト、`b` で[既存ファイルの扱い](#既存ファイルを退避するか選ぶ)を変えられる。
`u` で[本体を最新にする](#本体を最新にする---self-update)（更新できたら新しい setup で再起動する）。
`f` で[依存を更新する](#依存-flakelock-の更新)（`u` と違いその場では実行せず、
どちらのプリセットにも `flake.lock を更新` を `switch` の直前に足す。`[x]` が付いていれば
下の「実行される手順」にも出る）。
カスタムでは `bootstrap` の行で Space を押すと配下がまとめて切り替わる。

対象ホストは次の順で決める。違うものを使うなら `h` で選び直すか `--host <名前>`（`DOTFILES_HOST` も同じ）。

1. `~/dotfiles/flake.nix` が定義しているホスト（`tmp` など。[登録簿を上書きする側](#登録簿に載せずにマシンを足す)）
2. dotfiles-private に登録したこの PC のホスト（`nix/hosts/<user>@<短い hostname>.nix`。ローカル flake が clone の `nix/` を
   読んでいるときだけ。[後述](#dotfiles-private-に登録したホスト)）

1 を先に見るのは、あちらが登録簿を `//` で上書きするための場所だから。名前を書いた時点で「このマシンはこれ」という
意思表示になる。複数書いてあるときは**一番上**のものを採る（既定を変えたいときは行を入れ替える）。2 はその PC の値の
全部を持つホストなので、登録した PC では `--host` を付けなくてよい。ローカル flake・dotfiles-private 由来のときはヘッダに
`(ローカル flake)`・`(dotfiles-private)` と出る。`--host`・`DOTFILES_HOST`・`h` で、この PC を登録した名前と違うホストを選ぶと
警告する（止めない。最後の警告のまとめの `[対象ホスト]` にも載る）。

**どちらも無ければ推測せずに止まる**（終了コード 1。[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)）。
前は `$USER` と `uname` から型のホストを推測していたが、登録した PC でもローカル flake が clone を読んでいないだけで型の
ホストになり、git の署名などの値が黙って外れた。止めるときは選べる道を出す。

| 選べる道 | 向く PC |
| --- | --- |
| この PC を dotfiles-private に登録する（Claude Code で `pjp-dotfiles-register-host` skill） | dotfiles-private を読める PC。登録の前の 1 回は 3 で当てる（[新しいマシン](#新規マシンの手順)） |
| `~/dotfiles/flake.nix` に `tmp` を足す（[後述](#登録簿に載せずにマシンを足す)） | dotfiles-private を読めない PC。足したホストが既定の対象ホストになる |
| `--host <型>` を付ける（型は登録簿の `<user>@<system>`。`sandbox` は出さない） | 登録の前の 1 回・試しに当てるとき。型には WSL・1Password の署名・Dev Tracker などの PC の値が無いので、それらを使う PC で当て続けると外れる |
| `setup-local-flake.sh --initial` で初期用のホスト `initial` を書く（[後述](#新しい-wsl-の-pc)） | SSH 鍵も gh のログインもまだの、新しい WSL の PC。登録したら外す |

clone にこの PC のファイルがあるのにローカル flake が読んでいない（入力が無い・本体の stub を指す）ときは、先にそれと
読ませ方（`local-flake-migrate.sh prepare` で今の雛形へ移す。ローカル flake がまだ無ければ `--steps local-flake`）を出す。

止める時機は 2 つ。自動で決めたホストは `private-fetch`（dotfiles-private の取得）と `local-flake` のあとで決め直す
（この実行で作ったローカル flake・取ってきた登録を、同じ実行の switch に効かせる。変われば「対象ホストを選び直した」と出る）
ので、それで決まりうるときは手順を流し、決まらなければ switch の頭で止まる。決まりようがないとき（Nix が無い新しいマシン・
clone が無い・その手順を選んでいない・登録してあるのにローカル flake が読んでいない）は、手順を 1 つも流さずに止まる
（Nix を入れてから・`preflight-unlink` が symlink を外してから止まらないように）。`preflight-unlink` を流す「新しいマシン適用」
（`--new-machine`）では、登録が取得で来るかもしれないだけのときも先へ進まない（clone にこの PC のファイルが今あるときだけ進む）。
`--dry-run` では取得・ローカル flake の手順が流れないので、それに頼る決め直しは switch の行で「決め直せない」と出すだけにする。

どのホストをどう決めたかは `--which-host` で見られる（`<ホスト><TAB><決め方>`。決め方は `--host`・`DOTFILES_HOST`・`local`・
`private`・`menu`。決まらなければ選べる道を出して 1）。

自動化していないのは手順 0（マシンの登録）と
手順 5（mise の `config.toml` 整理）だけ。手順 7 (`chsh`) は
「必要なら」なのでプリセットには入れていないが、カスタムから選べる。

メニューを出さずに実行することもできる。

```sh
~/dotfiles/setup --new-machine            # 「新しいマシン適用」と同じ
~/dotfiles/setup --update                 # 「既存マシン更新」と同じ
~/dotfiles/setup --steps switch,bootstrap-mise
~/dotfiles/setup --list                   # 手順の id 一覧
~/dotfiles/setup --which-host             # 対象ホストと決め方 (自動判定の結果) を見るだけ
~/dotfiles/setup --new-machine --dry-run  # 走るコマンドを見るだけ
~/dotfiles/setup --new-machine --backup   # 既存ファイルを退避してから置き換える
~/dotfiles/setup --self-update --update   # 本体を最新にしてから switch
~/dotfiles/setup --flake-update --update  # 依存 (flake.lock) を更新してから switch
```

`~/dotfiles/setup` は実体への symlink なので、どちらから呼んでも同じ。
使う flake は `~/dotfiles/flake.nix` があればそちら、無ければリポジトリ側を指す
(既存マシンを移行するときは `--steps local-flake` を一度だけ実行する)。

Nix が入る前に走るので、依存は bash / coreutils / curl のみ
（jq も fzf も使えないのでメニューは自前描画）。
`bootstrap-*.sh` は glob で自動列挙するため、スクリプトを足しても
`setup.sh` の編集は要らない。

#### 既存ファイルを退避するか選ぶ

`programs.bash` は `~/.bashrc` / `~/.bash_profile` / `~/.profile` を書く。これらは
**ディストリの初期ファイルとして最初から在る**のが普通で、home-manager は自分が
作ったのではないファイルを消さないため、そのままでは switch がここで止まる。

```
Existing file '/home/pollenjp/.bashrc' would be clobbered by home-manager
```

`-b <拡張子>` を付けると `~/.bashrc.backup` へ改名してから置き換える。
付けるかどうかは好みが分かれるので、setup が決め打ちにせず選ばせる。

| 選択 | 結果 |
| --- | --- |
| 退避しない（既定） | 実ファイルが在ると switch が中断する。中身を見て手で退ける |
| `-b backup` で退避 | `<名前>.backup` へ改名してから置き換える。`main.bash` の追記も残る |

メニューではいつでも `b` で変更できる。加えて、**switch を含む実行を始めるときに
中断させる実ファイルが見つかれば、この画面を挟む**（見つからなければ訊かない）。

```
    退避しない
  ❯ -b backup で退避してから置き換える

────────────────────────────────────────────────────────
  下のファイルを <名前>.backup へ改名してから置き換える。
  中身 (main.bash の追記など) は残るので後から見比べられる。

  中断させる実ファイル (2 件):
    /home/pollenjp/.bashrc
    /home/pollenjp/.profile
```

メニューを通らない経路では引数か環境変数で指定する（既定は「退避しない」で、
中断させるファイルが在れば実行直前に警告が出る）。

```sh
~/dotfiles/setup --new-machine --backup       # -b backup
~/dotfiles/setup --new-machine --backup=bak   # -b bak (拡張子を変える)
~/dotfiles/setup --new-machine --no-backup    # 付けない (既定)
DOTFILES_BACKUP_EXT=bak ~/dotfiles/setup --update
```

> ⚠️ 退避先が既に在ると `-b` は失敗する（上書きしない）。setup は実行前に見つけて
> 知らせるので、古い `<名前>.backup` を消してから実行し直す。

`preflight-unlink.sh` が外すのは **symlink だけ**で、`~/.bashrc` のような実ファイルは
残す（中身を確認してから捨てたいので、消す判断はしない）。役割が分かれている。

#### bootstrap の実行順

`bootstrap-*.sh` は glob で自動列挙するので、**スクリプトを足しても `setup.sh` の編集は
要らない**。並びは既定では辞書順だが、それでは表せない依存がある。
`bootstrap-claude-plugins.sh` は `claude` を要求し、その `claude` を入れるのは
`bootstrap-mise.sh` なのに、辞書順では mise が最後尾に来てしまう。

そこで**スクリプト自身のヘッダ**に順序を書く。説明文を冒頭コメントから取っているのと
同じ考え方で、順序を `setup.sh` 側の一覧に持つと二重管理になるため。

```sh
# order: 10
```

小さいほど先に走る。**書かなければ 50** に落ちて従来どおり辞書順に並ぶので、
新しいスクリプトを足すときに意識する必要はない。同じ値のものは辞書順を保つ。

| スクリプト | order | 理由 |
| --- | --- | --- |
| `bootstrap-mise.sh` | 10 | rust (rustup) を入れ、前に mise で入れた `claude` を `[tools]` から外す（`claude` そのものは switch が `nix/pkgs/claude-code` で入れる） |
| `bootstrap-claude-plugins.sh` | 20 | `claude` を使う（前の mise の `claude` を外した後に流し、固定した版の `claude` を引く） |
| その他 | 50（既定） | 依存なし |
| `bootstrap-dotfiles-private.sh` | 50 | private な dotfiles-private を取る。中身を読む `bootstrap-ssh-config.sh` (60) より先ならよい (既定と同じ値を書いてある)。clone があれば、手順 2.4 `private-fetch` が同じ script を switch の前にも流し、そのときはこの手順を飛ばす |
| `bootstrap-pjp.sh` | 55 | `bootstrap-claude-skills.sh`（50）が取得した claude-skills の clone から、shim を `pjp-skills` として入れて (前の `~/.cargo/bin/pjp` は外す) 道具を作る。cargo は `bootstrap-mise.sh`（10）の rust が入れる（[後述](#claude-skills-の-rust-の道具-shim-の-pjp)） |
| `bootstrap-notion-tokens.sh` | 55 | `bootstrap-local-env.sh`（50）が `~/.config/pjp/env` を置き、group と other の権限を外した後に、Notion の API キーの行と権限を見る（[後述](#notion-の-api-キーの種類を宣言する)）。同じ 55 は辞書順なので `bootstrap-pjp.sh` より先（どちらも相手を使わない） |
| `bootstrap-agent-skills.sh` | 56 | public な agent-skills を取って 3 エージェントへ配る。private の `bootstrap-claude-skills.sh`（50）・`bootstrap-agy-skills.sh` と `bootstrap-codex-skills.sh`（55）の後（skill が private から agent-skills へ移ったとき、private の側が片付けた後に置く）で、`~/.claude/skills` を読む 60 の 2 つの前。`bootstrap-local-env.sh`（50）より後なので、agent-skills の skill の `pjp-env.txt` が欄に載るのは次の実行から（[後述](#公開の-skill-置き場-agent-skills)） |
| `bootstrap-child-rules.sh` | 60 | `pjp child rules sync` を打つ。前の shim の `~/.cargo/bin/pjp` が残っていると home-manager の `pjp` を覆うので、それを外す `bootstrap-pjp.sh`（55）の後（[後述](#子の運用ルールの既定-child-rulesmd)） |
| `bootstrap-claude-accounts.sh` | 60 | `bootstrap-claude-skills.sh`（50）・`bootstrap-agent-skills.sh`（56）が `~/.claude/skills` へ置いた skill を写す |
| `bootstrap-claude-mq-trust.sh` | 60 | Claude Code の既存 `.claude.json`（`~/.claude.json` と全アカウントの `~/.claude-<名前>/.claude.json` の既存通常ファイルのみ）へ `pjp mq` 専用ワーカーディレクトリの事前 trust を追記する（`dotfiles.claude.enable` のホストだけ） |
| `bootstrap-claude-skill-overrides.sh` | 60 | `bootstrap-claude-skills.sh`（50）・`bootstrap-agent-skills.sh`（56）が置いた skill の `SKILL.md`（pack の割り当て）と入口の skill（`pjp-pack-<pack>`）を読む（[後述](#skill-の一覧を枠に収める-pack-と同期された-skill)） |
| `bootstrap-mq-config.sh` | 60 | dotfiles-private（50）に `pjp/mq.toml` があれば `~/.config/pjp/mq.toml` へ張り、無ければ既定テンプレートを手元の変更を残して置き、このホストだけの値（`mq.host.toml`）を宣言していればそれも張り、あわせて専用ワーカーディレクトリ（`~/.local/state/pjp/mq/worker`）を事前作成する（[後述](#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq)） |
| `bootstrap-ssh-config.sh` | 60 | dotfiles-private（50）の `ssh/*.ssh_config` を `~/.ssh/config.d/` へ張る（[後述](#ssh-について)） |
| `bootstrap-t3-code.sh` | 70 | `bootstrap-claude-accounts.sh`（60）が claude のアカウント `t3`（`~/.claude-t3`）を用意した後に、T3 Code の settings.json の決めたキーを合わせ、状態（service・nix-ld・linger・claude-t3 のログイン・T3 Connect）を出す（`dotfiles.t3Code.enable = true` のマシンだけ（`# tool: t3Code`。minimum では既定で false）。[後述](#t3-code)） |

> ⚠️ `order:` は**説明の 1 行目より後ろ**に書くこと。先頭に置くとメニューの説明として
> 拾われてしまう。

#### 途中の警告のまとめ

手順を止めない警告（`!!` の行や ⚠ の枠。手順は ✔ のまま進む）は、長い出力の途中に 1 度
出るだけでは流れて気付かない。そこで `setup` は、その場に出すのに加えて、最後の「結果」の
直後に ⚠ の枠でまとめて出し直す（TKT-146）。見出しの行には出した手順の id（`--steps` に
渡す名前。`--self-update` の警告（本体を更新しなかった理由や、fetch を gh の資格情報で取れず ssh で
取ったこと）は `[本体の更新]`）を付け、直し方などの続きの行を下に並べる。警告が無ければ何も足さない。
本体を更新して `exec` し直したときも、それまでの `[本体の更新]` の警告は新しい `setup` が env で
受け取って載せる（一時ファイルは `exec` の前に消す）。

```
==> 結果
  ✔ home-manager switch
  ✔ ./nix/scripts/bootstrap-claude-env.sh
  …

⚠️ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ⚠️
⚠️  途中で出た警告が 2 件あります (どれも手順を止めていないので、上の出力に流れています)
⚠️ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ⚠️
⚠️  [本体の更新] 未 commit の変更があるので本体は更新しません。自分で pull してください:
         git -C /home/…/dotfiles status
⚠️  [bootstrap-claude-env] gh にログインしていません。Claude の git は gh の資格情報で GitHub へ HTTPS で通します。
       gh auth login --web -h github.com -p https -s workflow でログインするか (Authenticate Git の問いは n)、このマシンの flake で dotfiles.agents.gitViaGh.enable = false にしてください。
⚠️ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ⚠️

==> 残りの手作業
  …
```

途中の手順が ✖ で止まったときも、それより前の ✔ の手順の分は出す。✖ の手順の分は載せない
（まとめるのは手順を止めなかった警告。`setup` は最初の ✖ で止まるので、その手順の警告は
最後の手順の出力、つまり「[N/M] …」の見出しから「結果」までの中にある）。

`home-manager switch` が ✔ なら、その設定のモジュールの `warnings`（switch の出力に nix の
evaluation warning として 1 度出るもの。`dotfiles.notion.profile が未設定です` など）も
`[switch]` で載せる。nix の出力を写すと進捗表示が消えるので、switch の後に同じ設定の
`config.warnings` を `nix eval` で読み直して取る（eval cache が効けば 1 秒ほど。`--dry-run` では
読まない。読めなければ黙って飛ばす）。読めたときは、「残りの手作業」は古い雛形・
`notion.profile` の案内を出し直さない（未設定なら、その warning がまとめに載る）。雛形の版の印が今の雛形と
違うことの案内（[雛形が新しくなったら](#雛形が新しくなったら)）は別の話なので、読めたときも出す。

続きの行が長い警告（`pwsh.exe` の出力ごと残したものなど）は、頭の 6 行と末尾の 3 行（直し方は
末尾に来る）を残して間を省く。全部はその場の出力にある。

`bootstrap-*.sh` などを足す・直すときは、次の形に合わせる。

- 手順を止めない警告は `warn` で出す。引数は 1 つが 1 行で、2 つ目からは字下げした続きの行
  （直し方・手で打つコマンド）になる。各 script が同じ形の `warn()` / `summary_warn()` を持つ
  （単体で配り・テストするので共通のファイルにしない。`warn-helpers-test` が全部の振る舞いを比べる）
- ⚠ の枠のように出し方を自分で決めるときは、その場は今どおり出し、`summary_warn` で見出しと
  直し方だけをまとめに残す（状態の表などは残さない）
- `exit 1` で止まる前のエラーは今のまま `echo … >&2` でよい（まとめに載らない）

受け渡しは環境変数 `DOTFILES_SETUP_WARNINGS`。`setup` が手順ごとにファイルを渡し、`warn` /
`summary_warn` はそこへ同じ行を足す（`setup` の外で流したときは何もしない）。子の stderr を
写して拾う形にしなかったのは、stderr が端末でなくなり、⚠ の枠の色や nix の進捗表示が消える
ため（home-manager の warnings を写さずに読み直すのも同じ理由）。

### 新規マシンの手順

上から順に実行する。**2 と 4 と 6 と 7 は忘れやすいので注意**（前節のスクリプトを使えば漏れない）。

新しい PC の対象ホストは、dotfiles-private を読めるかで決め方が分かれる（setup は推測しない。[前述](#まとめて実行する)）。

| PC | 流れ |
| --- | --- |
| 新しい WSL の PC（SSH 鍵も gh のログインもまだ） | [下の「新しい WSL の PC」](#新しい-wsl-の-pc)。`setup-local-flake.sh --initial` で初期用のホスト `initial` を書いて当てる → 鍵と gh のあとで dotfiles-private に登録し、`setup-local-flake.sh --force` で `initial` を外す |
| dotfiles-private を読める（ほか） | 1. `./nix/scripts/setup.sh --new-machine --host <型>` で 1 回当てる（Nix と gh が入る）→ 2. `gh auth login --web -h github.com -p https -s workflow` で gh にログインしたあと（「Authenticate Git with your GitHub credentials?」は n） `~/ghq/github.com/pollenjp/dotfiles/nix/scripts/bootstrap-dotfiles-private.sh` で dotfiles-private を clone する（1 で取れていれば要らない）→ 3. Claude Code で `pjp-dotfiles-register-host` skill（dotfiles-private に登録する PR。入れ直した PC のように登録済みなら飛ばす）→ 4. merge し、`~/dotfiles/setup --steps private-fetch` で手元の clone を新しくする（登録したファイルが clone に来る）→ 5. ローカル flake が clone の `nix/` を読む形にする（下の「指し直し」）→ 6. `~/dotfiles/setup --which-host` が `<user>@<hostname><TAB>private` を出すのを確かめ、`~/dotfiles/setup --update`（`--host` なし。登録したホストが選ばれる） |
| dotfiles-private を読めない | 1. `./nix/scripts/setup.sh --steps local-flake` でローカル flake を置く → 2. `~/dotfiles/flake.nix` に `tmp` を足す（[後述](#登録簿に載せずにマシンを足す)。雛形のコメントの例を 1 段外して直す）→ 3. `~/dotfiles/setup --new-machine`（`tmp` が選ばれる） |

**指し直し**（ローカル flake の dotfiles-private の入力を、本体の空の stub から clone の `nix/` へ）: 1 回目に置いたローカル flake は、
clone がまだ無かったので stub を指している。setup はこれを自動では書き換えない（ユーザーのファイルなので）。

| ローカル flake | 指し直し方 |
| --- | --- |
| 値を書き足していない雛形のまま（`tmp` もほかの行も足していない） | `~/ghq/github.com/pollenjp/dotfiles/nix/scripts/setup-local-flake.sh --force` で作り直す（今の雛形で、clone の `nix/` を読む。退避は取らない） |
| 初期用のホスト `initial` だけを足した雛形（`--initial` で書いたまま） | 同じく `setup-local-flake.sh --force` で作り直す（`initial` も外れる。[下](#新しい-wsl-の-pc)） |
| 値を書き足したあと | `local-flake-migrate.sh` で値を引き継いで移す（[後述](#雛形が新しくなったら)。コーディングエージェントなら `pjp-dotfiles-apply-all` skill の [`references/local-flake-migrate.md`](./files/claude/skills/pjp-dotfiles-apply-all/references/local-flake-migrate.md) の手順。退避を取る） |

| # | やること | `--steps` の id | 備考 |
| --- | --- | --- | --- |
| 0 | マシンを登録する | — | 実機は dotfiles-private に登録する（`pjp-dotfiles-register-host` skill。Claude Code が入ってから。[後述](#dotfiles-private-に登録したホスト)）。それまでは `--host <型>` か、`~/dotfiles/flake.nix` に足したホストで当てる（上の流れ）。型だけで足りるなら登録は要らないが、毎回 `--host <型>` を付けるか、`DOTFILES_HOST` に書く（[後述](#マシンローカルの環境変数-configpjpenv)） |
| 1 | Nix を入れる（前節） | `nix-install` | |
| 2 | `./nix/scripts/preflight-unlink.sh` | `preflight-unlink` | `main.bash setup` 済みのマシンのみ |
| 2.4 | dotfiles-private を取得 | `private-fetch` | clone があれば switch の前に取得して fast-forward する（無ければ何もしない。6.5.1 が clone する） |
| 2.5 | `./nix/scripts/setup-local-flake.sh` | `local-flake` | `~/dotfiles` を用意する（[前述](#置き場所)） |
| 3 | `nix run ~/dotfiles#home-manager -- switch --flake ~/dotfiles#<host>` | `switch` | 初回はこの形。既存ファイルの扱いは[前述](#既存ファイルを退避するか選ぶ) |
| 3.5 | systemd の linger を有効にする | `linger` | `dotfiles.linger.enable = true`（既定は herdr-core と同じ。herdr-core を足した Linux か、グループ all の Linux なら true）のマシンで、linger が有効でなければ `sudo loginctl enable-linger` を打つ（ほかのマシンでは何もしない。NixOS では打たずに nixos-config を案内する。[後述](#ログアウトしても止めない-linger)） |
| 4 | `./nix/scripts/bootstrap-mise.sh` | `bootstrap-mise` | mise のグローバル設定・言語ランタイム・前に mise で入れた `claude` を外す（[後述](#claude-は-nix-の-package-で入れる)）・`cursor-agent`（`dotfiles.cursorAgent.enable` のホストだけ。[後述](#cursor-agent-も-mise-に置いている理由)）・rust（rustup。`privateSkills.enable` のホストだけ。[後述](#claude-skills-の-rust-の道具-shim-の-pjp)） |
| 4.1 | `./nix/scripts/bootstrap-claude-plugins.sh` | `bootstrap-claude-plugins` | Claude Code の公式プラグイン導入（後述） |
| 5 | `~/.config/mise/config.toml` を手で整理 | — | 既存マシンのみ（後述） |
| 6 | `./nix/scripts/bootstrap-claude-hook.sh` | `bootstrap-claude-hook` | Claude Code のフック登録（ガード・解説動画の知らせ・走り切りの念押し・1Password の承認の知らせ・ほかの repo への参照で止める・public な repo へ出す前に語を確かめる・設計の文書を `docs/` に書かせない・PR の assignee の念押し・`op.exe` の直打ちを止める） |
| 6.1 | `./nix/scripts/bootstrap-claude-statusline.sh` | `bootstrap-claude-statusline` | Claude Code の statusLine 登録 |
| 6.2 | `./nix/scripts/bootstrap-claude-env.sh` | `bootstrap-claude-env` | Claude のセッションに渡す env の登録（git の無署名・GitHub へは gh の HTTPS・plugin を https で取るのは[後述](#claude-のセッションだけ-git-の設定を変える)、Bash tool を bash で動かすのは[後述](#claude-code-の-bash-tool-を-bash-で動かす)、会話からの feedback の送信を止めるのは[後述](#claude-の会話からの-feedback-の送信を止める)） |
| 6.3 | `./nix/scripts/bootstrap-claude-skill-overrides.sh` | `bootstrap-claude-skill-overrides` | Claude Code の skill の見え方を `settings.json` の `skillOverrides` に書く。host option どおりの on / off（[後述](#claude-code-の-skill-を-host-ごとに止める)）と、pack の skill を名前だけ・claude.ai から同期された skill を Claude の一覧から外す（[後述](#skill-の一覧を枠に収める-pack-と同期された-skill)）。6.5 の後に走る |
| 6.4 | `./nix/scripts/bootstrap-claude-footer-links.sh` | `bootstrap-claude-footer-links` | Claude Code の footer に会話のチケットと PR と cc-page のリンクを出す設定の登録（[後述](#footer-に会話のチケットと-pr-と-cc-page-のリンクを出す)） |
| 6.4.1 | `./nix/scripts/bootstrap-claude-model-settings.sh` | `bootstrap-claude-model-settings` | Claude Code のモデルごとの値（`settings.json` の `modelSettings`）の登録。auto-compact の窓を 1M に固定する（[後述](#auto-compact-の窓を-1m-に固定する)） |
| 6.5 | `./nix/scripts/bootstrap-claude-skills.sh` | `bootstrap-claude-skills` | private な skill 置き場の取得（後述） |
| 6.5.1 | `./nix/scripts/bootstrap-dotfiles-private.sh` | `bootstrap-dotfiles-private` | private な dotfiles-private の取得 (取れなくても止めない。[`win/README.md`](../win/README.md#google-日本語入力)) |
| 6.5.2 | `./nix/scripts/bootstrap-pjp.sh` | `bootstrap-pjp` | claude-skills の Rust の道具の shim を `pjp-skills` として入れ、道具を作る (`pjp-skills --build`)。6.5 の後に走る（[後述](#claude-skills-の-rust-の道具-shim-の-pjp)） |
| 6.5.3 | `./nix/scripts/bootstrap-agent-skills.sh` | `bootstrap-agent-skills` | public な skill 置き場 agent-skills の取得と、Claude Code・Antigravity・Codex CLI への配置（`claude.enable`・`agy.enable`・`codex.enable` のいずれかのマシンだけ。`privateSkills.enable` によらない。[後述](#公開の-skill-置き場-agent-skills)） |
| 6.5.4 | `./nix/scripts/bootstrap-child-rules.sh` | `bootstrap-child-rules` | 子の運用ルールの既定を、手元の変更を残して `~/.config/pjp/child-rules.md` に配る（`dotfiles.herdrCore.enable` のマシンだけ。[後述](#子の運用ルールの既定-child-rulesmd)） |
| 6.5.5 | `./nix/scripts/bootstrap-mq-config.sh` | `bootstrap-mq-config` | `pjp mq` の手元設定を `~/.config/pjp/mq.toml` に配り（dotfiles-private に `pjp/mq.toml` があれば張り、アクセスできないホストでは既定テンプレートを手元の変更を残して置く）、このホストだけの値（`dotfiles.mq.worker`）を宣言していれば `~/.config/pjp/mq.host.toml` も張り、専用ワーカーディレクトリ `~/.local/state/pjp/mq/worker` を事前作成する（[後述](#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq)） |
| 6.5.6 | `./nix/scripts/bootstrap-claude-mq-trust.sh` | `bootstrap-claude-mq-trust` | Claude Code の既存 `.claude.json`（`~/.claude.json` と各アカウント `~/.claude-<名前>/.claude.json` の既存通常ファイルのみ）へ `pjp mq` 専用ワーカーディレクトリの事前 trust を追記する（`dotfiles.claude.enable` のホストだけ。[後述](#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq)） |
| 6.6 | `./nix/scripts/bootstrap-local-env.sh` | `bootstrap-local-env` | `~/.config/pjp/env` を置き、頭の「dotfiles が書く欄」を書き直す（[後述](#マシンローカルの環境変数-configpjpenv)） |
| 6.6.1 | `./nix/scripts/bootstrap-notion-tokens.sh` | `bootstrap-notion-tokens` | Notion の API キーを宣言したプロファイル（`dotfiles.notion.tokens`）ごとに、`~/.config/pjp/env` に変数の行があるかと権限を、値を出さずに確かめて知らせる（書き換えない。`claude.enable`・`agy.enable`・`codex.enable`・`privateSkills.enable` のいずれかのマシンだけ。[後述](#notion-の-api-キーの種類を宣言する)） |
| 6.7 | `./nix/scripts/bootstrap-claude-accounts.sh` | `bootstrap-claude-accounts` | `claude-personal` / `claude-work` が使う `~/.claude-<名前>/` を用意（[後述](#claude-code-のアカウントを分ける-claude-personal--claude-work)） |
| 6.7.1 | `./nix/scripts/bootstrap-t3-code.sh` | `bootstrap-t3-code` | T3 Code の settings.json の決めたキーを合わせ、状態を出す（`dotfiles.t3Code.enable = true` のマシンだけ。[後述](#t3-code)） |
| 6.7.2 | `./nix/scripts/bootstrap-herdr-app.sh` | `bootstrap-herdr-app` | dotfiles のキーと自作の mod・ハブの印を herdr-app に配る（`dotfiles.herdrApp.mods.enable`・`hub.enable` を明示したマシンだけ。[後述](#herdr-app-linux-のキーと-mod)） |
| 6.12 | `./nix/scripts/bootstrap-cc-pages.sh` | `bootstrap-cc-pages` | 公開 OSS の cc-pages を HTTPS で取得してビルドし、daemon を起こす（[後述](#長い応答を読む-web-ビューア-cc-pages)） |
| 6.13 | `./nix/scripts/bootstrap-path-shadow.sh` | `bootstrap-path-shadow` | PATH で Nix の ntn より先に来る、Nix のものでない ntn（前に install script で入れたもの）を警告する。消さない（[後述](#前に手で入れた-ntn-と-setup-の警告)） |
| 7 | `chsh` でログインシェルを変更 | `chsh` | 必要なら |
| 7.5 | WSL の eth0 の MTU を上限まで下げ続ける system の unit を入れる | `wsl-mtu-guard` | `wsl.mtuGuard.enable = true` のマシンだけ入れる（ほかのマシンでは何もしない）。中で `sudo` を呼ぶ（[後述](#wsl-の-eth0-の-mtu-を上限まで下げ続ける)） |
| 8 | WSL の `.exe` の起動を常時記録する system の unit を入れる | `exe-exec-trace` | `wsl.exeExecTrace.enable = true` のマシンだけ入れる（ほかのマシンでは何もしない）。中で `sudo` を呼ぶ（[後述](#wsl-の-exe-の起動を常時記録する)） |

#### 新しい WSL の PC

Windows の新しい PC の WSL には、初めは SSH 鍵 (1Password) も gh のログインも無い。そのうちに WSL の側の道具を入れられるよう、
ローカル flake に初期用のホスト `initial` を書いて当てる。Windows の側 (PowerToys・Google 日本語入力・herdr-app・OpenSSH など) は、Windows で
bootstrap と runner を流して入れる ([`win/README.md`「bootstrap」](../win/README.md#bootstrap-新しい-windows-で最初に流す))。
`initial` は dotfiles-private に登録するまでの踏み台で、登録したら外す (登録しない PC は [`tmp`](#登録簿に載せずにマシンを足す) を使う。
[ADR 045](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/045_wsl_initial_host_20261108T121659JST/README.md))。

前提: Windows に WSL を入れてある。

```sh
# 1. SSH 鍵も gh のログインも無いうちに
mkdir -p ~/ghq/github.com/pollenjp
git clone https://github.com/pollenjp/dotfiles.git ~/ghq/github.com/pollenjp/dotfiles
~/ghq/github.com/pollenjp/dotfiles/nix/scripts/setup-local-flake.sh --initial   # Windows のユーザー名は自動で引く
~/dotfiles/setup --new-machine     # Nix → switch (initial)

# 2. 手で: 1Password を入れて SSH agent を有効にし、gh にログインする (「Authenticate Git with your GitHub credentials?」は n)
gh auth login --web -h github.com -p https -s workflow

# 3. 登録して、initial を外す
~/ghq/github.com/pollenjp/dotfiles/nix/scripts/bootstrap-dotfiles-private.sh   # gh の資格情報で clone する
#    Claude Code で pjp-dotfiles-register-host (元にするホストは initial) → PR を merge
~/dotfiles/setup --steps private-fetch
~/ghq/github.com/pollenjp/dotfiles/nix/scripts/setup-local-flake.sh --force     # initial を外し、clone の nix/ を読む雛形にする
~/dotfiles/setup --which-host        # <user>@<hostname><TAB>private
~/dotfiles/setup --update
```

- `initial` に書くのは `username`・`system`・`group = "minimum"`・`wsl.enable`・`wsl.windowsUserName` と、
  minimum に足す道具 (Claude Code 一式・claude-skills・herdr-core・cc-pages・ntn・git の名前とメール。設定グループの既定が personal だったときと
  同じ道具から、旧 herdr の行 (`dotfiles.herdr.enable`・`dotfiles.herdr.hub.enable`) と Windows の道具を外したもの。[前のグループから移す](#前のグループから移す)・[旧 herdr をやめた](#旧-herdr-をやめた))
  だけ。1Password (鍵がまだ無い)・`exeExecTrace`・`mtuGuard`・Dev Tracker は、登録のときに足す
- Windows のユーザー名は `private-host.sh windows-user` (`$env:USERNAME`) で引き、`/mnt/c/Users/<名前>` があるかを確かめる。
  ユーザーのフォルダの名前を変えた PC では、止まって候補を出すので、`--windows-user <フォルダの名前>` で渡す
- 既に `~/dotfiles/flake.nix` があるとき: `initial` があれば触らない。今の雛形のまま (手を入れていない。`tmp` の例の
  Windows のユーザー名の違いは、手を入れたと見ない) なら差し込む。手を入れてあれば書かずに止まり、手で足す塊を出す
  (`--force --initial` で作り直すと、手で足した値は消える)
- 雛形の本文は変えずに、描いたあとで `tmp` の例の後ろに `initial` の塊を差し込む。`tmp` の例 (コメント) の `windowsUserName`
  にも同じ名前を入れる。雛形の版の印は変わらない
- 対象ホストが `initial` の間は、setup が残りの手作業に次の段 (上の 2・3) を出す。clone にこの PC のファイルが来たのに
  `initial` を選んでいれば、外し方 (`--force`) を出す (ローカル flake のホストは、登録したホストより先に選ばれる)
- 初回の setup では、private な repo (claude-skills・dotfiles-private・cc-pages) は取れずに警告が出る (鍵も gh のログインも
  無いため。止まらない)。gh にログインしたあとの `--update` で取れる

#### 1. 初回のブートストラップ (手順 3)

**`home-manager` コマンドはまだ存在しない。** `programs.home-manager.enable` が CLI を
profile へ入れるのは *初回の activate が成功した後* なので、1 回目は flake から直接実行する。

```sh
nix run ~/dotfiles#home-manager -- switch --flake ~/dotfiles#<ホスト>
```

> ⚠️ `nix run home-manager -- ...` (レジストリ経由) は使わないこと。
> nixpkgs 同梱の別バージョンが実行され、`flake.lock` で固定した home-manager
> モジュールとバージョンがずれる。上の `~/dotfiles#home-manager` なら
> lock と同じバージョンが使われる。

`#` の後ろはホストの名前（登録簿の型・dotfiles-private に登録した名前・`~/dotfiles/flake.nix` に足した名前）。

#### 2. mise の初期化 (手順 4)

```sh
./nix/scripts/bootstrap-mise.sh
```

`~/.config/mise/config.toml` は **Nix 管理下に置いていない**（mise が実行時に書き換える
ファイルなので store に置けない）。そのため `home-manager switch` だけでは作られず、
**新規マシンでは go / node が入らないまま**になる。このスクリプトで初期化する。

冪等なので何度実行してもよい。詳細は後述の「mise との役割分担」を参照。遅延（`minimum_release_age`）は
option の値を書く（[遅延を期間付きで緩める](#遅延-minimum_release_age-を期間付きで緩める)）。

`claude` はここでは入れない（home-manager の switch が `nix/pkgs/claude-code` で入れる。[後述](#claude-は-nix-の-package-で入れる)）。前に mise で入れた
`claude` が `[tools]` に残っていれば、ここが外す。Cursor の CLI（`cursor-agent`）は、リリースの頻度が `flake.lock` の更新周期に合わないのでここで入るが、
入れるのは `dotfiles.cursorAgent.enable` が true のマシンだけ（`minimum` では既定で入れず、`all` では入れる。[理由と入れ方](#cursor-agent-も-mise-に置いている理由)）。

#### 2.1 Claude Code の公式プラグイン (手順 4.1)

```sh
./nix/scripts/bootstrap-claude-plugins.sh
```

公式 marketplace（`anthropics/claude-plugins-official`）を登録し、
`superpowers` / `frontend-design` / `playwright` / `claude-security` を導入する。
足したいプラグインはスクリプト冒頭の `plugins` 配列に書く。

**なぜ他の `bootstrap-claude-*.sh` のように jq で `settings.json` を書かないのか。**
プラグインだけはそれでは足りない。`enabledPlugins` は「既に入っているものを有効にする」
フラグでしかなく、書いても**実体は取得されない**（使い捨ての `CLAUDE_CONFIG_DIR` に
`enabledPlugins` だけを書いて実セッションを起動し、`installed_plugins.json` が `{}` の
ままであることを確認済み）。marketplace の登録も別途要る。どちらも CLI が
`settings.json` へ書く（`extraKnownMarketplaces` / `enabledPlugins`）ので、
このスクリプトは jq を触らない。

冪等。既に在れば `already installed` と出るだけで、**版は上げない**
（`plugin update` は呼ばない。「先端は取らない」方針に合わせている）。

`claude` が見つからないときは警告を出して **exit 0** する。`setup.sh` は手順が 1 つ
失敗すると残りを走らせないので、ここで落とすと後続の bootstrap が巻き添えになるため。
marketplace の clone は SSH（`git@github.com:`）で行われるので GitHub の鍵が要る。
鍵が無くて失敗した場合も同じく exit 0 で流す。

入れられないプラグインがあっても止めず、警告して残りを入れる（exit 0。警告は[まとめ](#途中の警告のまとめ)にも出る）。
手元の marketplace の一覧が古いと、足したばかりのプラグインは `Plugin "…" not found in marketplace` で入らない。
`claude plugin marketplace update claude-plugins-official` で一覧を新しくしてから、
`~/dotfiles/setup --steps bootstrap-claude-plugins` で入れ直す。`claude-personal` / `claude-work` の dir で
`bootstrap-claude-accounts` が同じ警告を出したら、update に `CLAUDE_CONFIG_DIR=~/.claude-<名前>` を付け、
`--steps bootstrap-claude-accounts` で入れ直す。

**Claude Security（`claude-security`、beta）。** `/claude-security` で、頼んだときだけ repo か diff を多数の agent で
調べ、パッチ案を作る（自動では当てない。[docs](https://code.claude.com/docs/en/claude-security)）。前提は次のとおり。

| 前提 | この dotfiles での扱い |
| --- | --- |
| PATH の `python3`（3.9 以上・標準ライブラリだけ） | nixpkgs の `python3` を入れる（[後述](#python3-と-uv)）。無い・古いと `/claude-security` のメニューが警告を出し、スキャンも修正も動かない |
| dynamic workflows | 有料プランか API が要る。Pro のアカウントは `/config` の Dynamic workflows を on にする（dotfiles では設定しない） |
| git | `programs.git`（`home/modules/git.nix`）が入れる |

- `git push`・`gh pr create` の後に、スキャンを勧める案内がユーザーにだけ出る（plugin のデータの dir、つまりアカウントごとに
  5 回まで。subagent の中では出ない）。止めるなら `CLAUDE_SECURITY_SCAN_TIP=off`
- スキャンの結果は repo の `CLAUDE-SECURITY-<時刻>/` に書かれる（中に自前の `.gitignore` を置く）
- hook は外へ通信しない（metrics は Claude Code に渡す JSON を標準出力に出すだけ）

> `claude` は home-manager の switch（手順 3）が `nix/pkgs/claude-code` で入れる。前に mise で入れた `claude` は `bootstrap-mise.sh`（`order: 10`）が
> `[tools]` から外し、その後にこちら（`order: 20`）が走るので、固定した版の `claude` を引く（[後述](#bootstrap-の実行順)）。

#### 3. private な skill の取得 (手順 6.5)

```sh
./nix/scripts/bootstrap-claude-skills.sh
```

`pollenjp/claude-skills`（private）を clone して `~/.claude/` へ繋ぐ。
詳細は後述の「Claude Code > private な skill 置き場」を参照。

**private リポジトリなので SSH 鍵（gitViaGh のマシンでは先に試す gh の資格情報でもよい）が要る**が、
取得に失敗しても**エラーにはならない**。
警告を出して正常終了するので、`setup.sh` の後続（`bootstrap-mise` など）はそのまま走る
（この dotfiles は public で、claude-skills を取れないマシンでも通す必要があるため）。

失敗したときは `~/.claude/` に一切触らない（リンクを張りも消しもしない）。鍵を用意した
あとで、この手順だけ実行し直せばよい。

```sh
~/dotfiles/setup --steps bootstrap-claude-skills
```

このリポジトリを使わないマシンでは、この手順ごと飛ばしてよい。

取れた clone に Rust の道具 (claude-skills の W0-1 から) があれば、続く手順 6.5.2 (`bootstrap-pjp`) が shim を `pjp-skills` として入れて道具を作る
（[後述](#claude-skills-の-rust-の道具-shim-の-pjp)）。clone を取り直したあとに流し直すなら `--steps bootstrap-claude-skills,bootstrap-pjp`。

#### 3.1 public な skill の取得 (手順 6.5.3)

```sh
./nix/scripts/bootstrap-agent-skills.sh
```

`pollenjp/agent-skills`（public）を HTTPS で clone して、Claude Code・Antigravity・Codex CLI の skill 置き場へ配る。public なので
鍵も gh のログインも要らない。取れなくても**エラーにはならない**（警告を出して正常終了し、前に配ったものは残す）。詳細は後述の
「Claude Code > 公開の skill 置き場 (agent-skills)」を参照。

```sh
~/dotfiles/setup --steps bootstrap-agent-skills
```

#### 4. ログインシェルの変更 (手順 7)

`programs.fish.enable` は fish を**インストールするだけ**で、ログインシェルには設定しない
（`/etc/passwd` の変更は home-manager の管轄外）。必要なら手で変更する。

```sh
command -v fish | sudo tee -a /etc/shells
chsh -s "$(command -v fish)"
```

### 2 回目以降

初回の activate が終われば `~/.nix-profile/bin/home-manager` が入るので、
以後は短く書ける。

```sh
home-manager switch --flake ~/dotfiles#<ホスト>
```

`~/dotfiles/setup --update`（メニューの「既存マシン更新」）は、これに加えて
`linger` と `bootstrap-*` と `wsl-mtu-guard`・`exe-exec-trace` も走らせる（[前述](#まとめて実行する)。どれも冪等）。ホスト名を
覚えていなくてよく、スクリプトが増えていても取りこぼさないのでこちらが楽。dotfiles-private に登録した PC では
`--host` を付けない（setup が登録したホストを選ぶ。[後述](#dotfiles-private-に登録したホスト)）。登録していない PC では、
`~/dotfiles/flake.nix` に足した `tmp` が選ばれる（どちらも無ければ止まる）。

ただし**これは手元の checkout を適用するだけ**で、リモートの変更も依存の新しい版も取ってこない。
本体ごと最新にするなら `--self-update`（[前述](#本体を最新にする---self-update)）、
nixpkgs / home-manager も上げるなら `--flake-update`（[前述](#依存-flakelock-の更新)）を足す。

```sh
~/dotfiles/setup --self-update --update                  # 本体
~/dotfiles/setup --flake-update --update                 # 依存
~/dotfiles/setup --self-update --flake-update --update   # 両方 (pull -> lock 更新 -> switch)
```

**`command not found` になる場合**は `~/.nix-profile/bin` が PATH に無い。
Nix インストーラが用意する profile スクリプトを読み込む (ログインし直すか、以下を実行):

```sh
. ~/.nix-profile/etc/profile.d/nix.sh    # single-user install
. /etc/profile.d/nix.sh                  # multi-user install
```

シェル設定を home-manager が持つ Stage 5 以降は、この PATH 設定も宣言的に入る。

## マシン登録簿 (hosts/default.nix)

1 エントリが 1 ホスト。マシンごとの差は `mkHome` に渡す値で吸収する。

> public のこの登録簿には、型（`pollenjp@x86_64-linux`・`pollenjp@aarch64-linux`・`pollenjp@aarch64-darwin`）と検証用の
> `sandbox` だけを置く（[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)）。実機（その PC の値の全部を持つホスト）は dotfiles-private の `nix/hosts/` に
> 登録し（[後述](#dotfiles-private-に登録したホスト)・[ADR 026](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/026_dotfiles_private_hosts_20261020T215857JST/README.md)）、
> dotfiles-private を読めない PC は `~/dotfiles/flake.nix` にホストを足す（[後述](#登録簿に載せずにマシンを足す)）。下の `mkHome` の
> 引数は、どちらで書くときも同じ。型は、どちらもまだ無い PC を `--host <型>` で 1 回当てるためのもの。

| 引数 | 既定 | 用途 |
| --- | --- | --- |
| `username` | (必須) | Linux / macOS 側のユーザー名。`$USER` と一致しないと activate が中断する |
| `system` | (必須) | `x86_64-linux` / `aarch64-linux` / `aarch64-darwin` |
| `homeDirectory` | `/home/<username>`（darwin は `/Users/<username>`） | 検証用に逃がしたいときだけ指定する |
| `group` | （書かない = `"minimum"`） | 設定グループ（`"minimum"`・`"almost"`・`"all"`。道具の集合）。グループに入る道具の switch が既定で on になる（[設定グループ](#設定グループ)） |
| `wsl` | `{ }` | WSL 固有の設定（下記）。省略すれば非 WSL マシン |
| `onePassword` | `{ }` | `onePassword.enable = true` で 1Password を git の署名に使う（WSL ならホスト側 Windows の、それ以外はこのマシンの 1Password。[git について](#git-について)） |
| `claude` | `{ }` | Claude Code まわり（`enable`・`privateSkills.enable`・`devTracker.enable`（どれも既定は all だけ on）・`gitViaGh.enable`・`notion.*`・`videoOffer.autoStart.enable`・`heavyJobs.limitPercent`。[足したホストに書く値](#足したホストに書く値)） |
| `modules` | `[ ]` | `mkHome` の引数に無い option（`dotfiles.ccPages.port` など）と、home-manager の設定 |

### WSL 固有の設定は入れ子で渡す

`wsl` は入れ子の attrset で、**親が有効なときだけ子が意味を持つ**という関係を
そのまま構造にしてある。平坦なフラグの並びだと「どの組み合わせが有効なのか」が
読み取れないため。

```nix
wsl = {
  enable = true;               # WSL か
  windowsUserName = "alice";   # ホスト側 Windows のユーザー名 (/mnt/c/Users/<名前>。1Password の op-ssh-sign のパスに使う。例は作り物)
  exeExecTrace.enable = true;  # WSL から起動された .exe を常時記録するか（後述）
  mtuGuard.enable = true;      # eth0 の MTU を上限（mtuGuard.maxMtu。既定 1350）まで下げ続けるか（後述）
};
onePassword.enable = true;     # 1Password で git の署名をするか（WSL ならホスト側 Windows の 1Password）
```

`onePassword` は `wsl` の外に置く（WSL でないマシンでも使うため。[ADR 022](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/022_one_password_outside_wsl_20261018T105655JST/README.md)）。
git の署名で見ると、組み合わせは次の 4 通り。

| マシン | 指定 | git の署名 |
| --- | --- | --- |
| 非 WSL / 1Password 無し | どちらも書かない | 署名の設定を書き出さない |
| 非 WSL / 1Password 有り | `onePassword.enable` | openssh の `ssh-keygen` が `SSH_AUTH_SOCK` のエージェントで署名する |
| WSL / 1Password 無し | `wsl.enable = true;` | 署名の設定を書き出さない |
| WSL / 1Password 有り | `wsl.enable`・`windowsUserName`・`onePassword.enable` | Windows 側の `op-ssh-sign-wsl.exe` を経由して署名する |

`wsl.windowsFiles` (WSL の setup が `win/` を Windows へ配る仕組みと、Windows の道具の switch) はやめた。書いても何もせず、
消すよう警告が出る。Windows の側は Windows の runner が受け持つ（[後述](#windows-側のファイルを配る)）。

公開の登録簿には WSL の型が無い（型は `<user>@<system>` の 3 つ）。WSL の PC は、初回を `pollenjp@x86_64-linux` で当て、
dotfiles-private に登録するとき（読めない PC は `~/dotfiles/flake.nix` に足すホスト）に `wsl` と `onePassword` の値を書く
（[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)。setup は推測しないので、WSL だからといって `<user>@wsl` を選ぶこともない）。

> 1Password を使わないマシンで署名設定を書き出さないのは、`commit.gpgSign = true`
> だけが残ると署名鍵が見つからず `git commit` そのものが失敗するため。
> 「署名しない」も正当な構成として扱っている。

`windowsUserName` の値は WSL 上で次を実行すると判る（Nix の評価は純粋なので
自動取得はできない。`getEnv` や `--impure` は `nix flake check` を壊す）。

```sh
pwsh.exe -NoProfile -Command '$env:USERNAME'
```

階層で表現しきれない「親が false なのに子が true」は `assertions` で評価時に止まる。

- WSL で `onePassword.enable` が true なのに `wsl.onePassword.windowsUserName`（既定は `wsl.windowsUserName`）が無い
- `wsl.exeExecTrace.enable` が true なのに `wsl.enable` が false
- `wsl.mtuGuard.enable` が true なのに `wsl.enable` が false

`exeExecTrace`・`mtuGuard` は 1Password の有無とは別に選べる。公開の登録簿には WSL のホストが無いので、CI は WSL・1Password・
`exeExecTrace`・`mtuGuard` を入れた作り物のホスト（flake の checks の `home-wsl-example`）を build して確かめる。

### 設定グループ

ホストは**設定グループ**を 1 つ選ぶ（`mkHome` の `group`）。グループは**道具の集合**で、グループに入る道具の switch は全部既定で on、
入らない道具は既定で off になる（[ADR 109](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/109_host_groups_minimum_all_20261126T113247JST/README.md)。
前は道具の種類の段の組だった。[ADR 057](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/057_host_setting_groups_20261115T111656JST/README.md)）。
グループを書かないホストは `minimum`。

| グループ | 入る道具 |
| --- | --- |
| `minimum`（既定） | どの PC にも初めからあってほしいもの: switch の無い基本の道具（shell（fish・bash）・starship・git・ssh・vim と neovim・tmux・CLI（rg・fd・jq・fzf・gh・ghq など）・mise・direnv・python）と、証明書の束（`osCaBundle.enable`）・掃除（`cleanup.enable`） |
| `almost` | `all` から `all` だけの Windows 道具（`windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval`・`windowsVsCode`）を除いた全部（Linux 側で入る道具は `all` と同じ。Windows のホストでこれらを入れずに他の全部を入れたい PC 向け） |
| `all` | 道具を全部（`minimum`・`almost` の全部と、Windows の `windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval`・`windowsVsCode` を含むほかの道具の switch の全部） |

ほとんどのホストは `minimum` にして、使う道具をホストのファイルで 1 つずつ足す（何に頼っているかが、ホストのファイルで分かる）。`almost`・`all` は
道具が増えるとそれも既定で入るので、全部入れてよい PC だけにする（Windows で `all` だけの `windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval`・`windowsVsCode` を外すなら `almost`）。

- **`almost`・`all` は、道具の前提もそろう PC で選ぶ。** 前は既定で off だった道具も入る。評価は止まらないが、前提が無いと使うときに困るものがある:
  - `onePassword.enable`: git の commit を 1Password の SSH agent の鍵で署名する（agent に Signing の鍵が無いと `git commit` が止まる）
  - `opReason.sshRelay.enable`（WSL）: WSL の ssh が op-reason の中継へ向く。Windows の側を置くのは runner なので、
    Windows のホストの値（`win/hosts/*.toml`）も `almost` / `all` にするか `[tools]` に `opReasonSshRelay = true` を書く
  - `devTracker.enable`: Notion の宛先 `notion.profile` を書く（書かないと評価のたびに warning が出る）
  - 前提のそろわない道具は、`almost`・`all` のホストのファイルで `false` を書いて外す（親の道具を外したら、それに頼る道具も外す。下の「道具どうしの依存」）

- 道具の switch の既定は「グループに入る && そのマシンで効く」。WSL だけの道具（`wsl.exeExecTrace.enable`・`wsl.mtuGuard.enable`）・
  Linux だけの道具（`herdrCore.enable`・`t3Code.enable`）などは、合わないマシンでは
  `almost`・`all` でも既定で off になる（評価は止まらない。ホストが素の値で on にすると、今までどおり評価で止まるものもある）。道具ごとの効く条件は
  [`nix/groups.md`](./groups.md)
- `wsl.enable`・`wsl.windowsUserName` は道具でなくマシンの事実で、グループでは決めない（ホストが書く）
- `linger.enable` は `herdrCore.enable` に従う（herdr-core を足せば付いてくる。[後述](#ログアウトしても止めない-linger)）
- どれも option の既定（優先度 1500）なので、ホストのファイルは素の値でどの道具も足し引きできる（`mkForce` は要らない）

| 道具の switch | 止めるもの |
| --- | --- |
| `claude.enable` | `~/.claude`（CLAUDE.md・hook・skill・agent・command・status line）・Claude Code 向けの state・`claude-<名前>`・`agent-selector`・abbr / alias の `c`・`cs`・`claude-selector`・setup の bootstrap-claude-*（6 本。clone 取得は `privateSkills.enable` 側）と `claude` の package（`nix/pkgs/claude-code`）。agent-skills の skill の claude への配置（setup の bootstrap-agent-skills。`agy.enable`・`codex.enable` も同じく、そのエージェントの分） |
| `dotfiles.herdrCore.enable` | herdr-core（hc。Linux だけ）・setup の bootstrap-child-rules（子の運用ルール） |
| `dotfiles.herdrApp.enable` | herdr-app（desktop app。Linux で `herdrCore.enable` も on のときだけ。[後述](#herdr-app-linux-を-nix-で入れる)） |
| `dotfiles.herdrApp.mods.enable`・`hub.enable` | dotfiles のキーと自作の mod（`hub` はハブの mod pjp-spaces と layout pjp-main も）を herdr-app に配る setup の手順 bootstrap-herdr-app の中身（`~/.local/state/dotfiles/herdr-app.json` の値。グループでは on にならず、明示したホストだけ。[後述](#herdr-app-linux-のキーと-mod)） |
| `dotfiles.linger.enable` | setup の手順 linger（`sudo loginctl enable-linger`。既定は `herdrCore.enable` と同じ。有効にした linger は外さない） |
| `privateSkills.enable` | setup の bootstrap-claude-skills（agent-skills-private の clone 取得と `~/.local/state/dotfiles/agent-skills-private-dir` の書き出し）・`bootstrap-pjp`・`bootstrap-local-env`（旧 `claude.privateSkills.enable` も後方互換エイリアスあり） |
| `dotfiles.ccPages.enable` | cc-pages の unit と config.toml・setup の bootstrap-cc-pages |
| `dotfiles.herdr.hub.enable` | Linux では何も止めない（読むのは Windows の runner だけ。ホストの値の `[tools] herdrHub` で、herdr-app のハブ `%USERPROFILE%\h`。[`win/README.md`](../win/README.md#claude-skills-と-windows-のハブ-w0-2)・[旧 herdr をやめた](#旧-herdr-をやめた)）。Linux の herdr-app をハブの画面にするのは `dotfiles.herdrApp.hub.enable` |
| `dotfiles.ntn.enable` | ntn の package と `ntn.json`・setup の bootstrap-ntn・bootstrap-path-shadow |
| `dotfiles.glab.enable` | GitLab の公式 CLI (`glab`。nixpkgs の `pkgs.glab`。認証設定は置かない。[後述](#gitlab-の-cli-glab)) の package |
| `dotfiles.codex.enable` | Codex CLI (OpenAI のコーディング エージェントの CLI。GitHub の release の package を Windows と同じ版で入れる `nix/pkgs/codex`) の package |
| `dotfiles.git.identity.enable` | git の名前とメール（`user.name`・`user.email`・pollenjp-sub の includes） |

ほかの道具（`onePassword.enable`・`devTracker.enable`・`cursorAgent.enable`・`t3Code.enable` など）も同じく、`almost`・`all` なら既定で on、
`minimum` なら使うホストが入れる。Windows の道具（Claude Code・herdr-app・ntn・Codex CLI・Tailscale・sshd・Cua Driver など）は Nix の switch でなく、
Windows のホストの値の `[tools] windowsXxx` で選ぶ（[`win/README.md` の「ホストの値」](../win/README.md#ホストの値)）。グループと道具の表は `nix/lib/groups.nix` にあり、`options.nix` の既定（`builtins.elem config.dotfiles.group [ "almost" "all" ]` と
効く条件の素の式）と合っていることを flake の checks の `groups-state` が環境の組（WSL・WSL で Windows のユーザー名なし・
WSL でない Linux・macOS）ごとに確かめる。

```nix
# minimum に使う道具を足したホスト (例。値は作り物)
mkHome {
  username = "alice";
  system = "x86_64-linux";
  group = "minimum";
  onePassword.enable = true;
  claude.enable = true;
  privateSkills.enable = true;      # agent-skills-private (Dev Tracker に要る)
  devTracker.enable = true;
  notion.profile = "work";
  modules = [
    {
      dotfiles.herdrCore.enable = true;
      dotfiles.ntn.enable = true;
      dotfiles.git.identity.enable = true;  # 個人の名前とメールで commit する PC なら
    }
  ];
}

# 道具をほとんど足さない PC (~/dotfiles/flake.nix の tmp。例。値は作り物): 許可の出た道具だけを足す
tmp = dotfiles.lib.mkHome {
  username = "alice";
  system = "x86_64-linux";
  group = "minimum";
  claude.enable = true;   # Claude Code の利用の許可が出たら (claude-skills・cc-pages・herdr-core は入らない)
  modules = [
    {
      # minimum では git の名前とメールが入らない。そこで使うものを書く
      programs.git.settings.user = {
        name = "Alice Example";
        email = "alice@example.com";
      };
    }
  ];
};
```

- **git の名前とメールを足さない PC は、使うものを書く。** 書かなければ git は commit の前に「Please tell me who you are」で止まる（個人の名前で
  commit してしまうことは無い）
- **道具どうしの依存は評価で止まる。** `dotfiles.privateSkills.enable` は `claude.enable`・`agy.enable`・`codex.enable` のいずれかが、`dotfiles.devTracker.enable` は
  `dotfiles.privateSkills.enable` が要る（`minimum` のホストで道具を 1 つずつ足すときの、足し忘れに気づくため）。`all` で親の道具を
  `false` にしたら、それに頼る道具にも `false` を書く（止まったときの文が、どれを書くかを出す）
- **setup もグループに従う。** home-manager が on/off を `~/.local/state/dotfiles/group.json`（version 2。`group` と `tools`）に置き、setup は
  bootstrap-*.sh の冒頭の `# tool: <key> (<option>)` の道具が off のホストで、その手順を流さずに飛ばす（結果に `↷ … (このホストでは off)`）。
  `group.json` が無い前の世代は今までどおり全部流す。実行の頭には、対象ホストのグループを 1 行出す（`グループ: minimum (ホストで選んだ)`。
  選んでいなければ「選んでいない。既定」と、下の「前のグループから移す」の場所をもう 1 行）
- **off にしても、前に入れたものは消さない。** setup が見なくなるだけ（前に mise で入れた claude は外すコマンドを 1 行出す。clone した repo・
  `~/bin/cc-pages`・Windows のアプリは残る。消し方はそれぞれの節）
- dotfiles-private を読めない PC は今までどおり `~/dotfiles/flake.nix` の `tmp` に置く。雛形の tmp の例（コメント）に、グループの選び方と
  道具の行が入っている
- CI は `minimum` の作り物のホスト（`nix/lib/group-examples.nix`）を build し、`minimum` に入らない道具のものが無いことと、入る package・
  ファイル・unit の並びが fixture（`nix/tests/fixtures/group-minimum/`）と同じことを確かめる（`group-minimum-state`）。`all` の作り物のホスト
  （WSL・WSL でない Linux）も build し、道具が全部 on でも止まらないことを見る。**道具を足したら `minimum` に入れるかを決める
  （`all` には必ず入る）**: 入れないなら道具の switch で止め（既定は `builtins.elem config.dotfiles.group [ "almost" "all" ]` と効く条件）、入れるなら fixture に足す
  （決め忘れると、どの PC にも入り、ここで違いとして出る）

グループと道具の表（`minimum`・`almost`・`all` に入るかと効く条件）と、作り物のホスト（`minimum`・`minimum` に Claude Code だけを足したもの・`almost`・`all` の
2 つ）の値の表は [`nix/groups.md`](./groups.md)（生成物。`nix eval --raw ./nix#lib.groupsDoc > nix/groups.md` で出し直し、古ければ CI の
`groups-doc` が落ちる）。

#### 前のグループから移す

前のグループ（`personal`・`company`・`client`）と段の switch（`aiTools.enable`・`personalAccounts.enable`）は、書くと評価が止まる（移し方の
案内が出る）。黙って読み替えない。前と同じ道具にするには、`group = "minimum";` に次の行を足す。

| 前 | 足す行 |
| --- | --- |
| `personal`（前の既定。グループを書かなかったホストも） | `claude.enable`・`privateSkills.enable`・`dotfiles.herdrCore.enable`（Linux だけ）・`dotfiles.ccPages.enable`・`dotfiles.ntn.enable`・`dotfiles.git.identity.enable`。Windows のホストの値は `[tools]` に `windowsClaudeCode`・`windowsHerdr`・`windowsClaudeAccounts`・`windowsClaudeDesktop`・`windowsNtn` も |
| `company` | `claude.enable`・`dotfiles.herdrCore.enable`（Linux だけ）と、ホストで足していた道具。Windows のホストの値は `[tools]` に `windowsClaudeCode`・`windowsHerdr` も |
| `client` | ホストで足していた道具だけ |

- どれも `true` にする行（`dotfiles.<…>` の行は `modules` に、`claude.<…>` は mkHome の引数の組にも書ける）。`linger` は
  `herdrCore` に従うので書かなくてよい
- 登録簿の型・`sandbox`（`nix/hosts/default.nix`）・`setup-local-flake.sh --initial` の `initial`・雛形の `tmp` の例は、`personal` の行を書いた形
- 前の版の `setup-local-flake.sh --initial` が書いた `initial`（グループを書いていない）で当てている PC（登録の途中）は、本体を新しくすると
  `minimum` に縮む（Claude Code と dotfiles の skill が世代から外れる）。登録の前なら `~/dotfiles/setup-local-flake.sh --force --initial` で今の
  `initial` に書き直す（initial のほかに手で足した値の無い雛形なので、作り直してよい。setup も案内する）
- Windows のホストの値（dotfiles-private の `win/hosts/*.toml`）は `group = "minimum"` と、`[tools]` に同じ道具の行
  （[`win/README.md` の「ホストの値」](../win/README.md#ホストの値)）
- 書き直す前と後で、ホストの要約（下の `private-host.sh summary`）の「入る道具」が同じかを見る
- Windows の OpenSSH を固定した版に入れ替える `windowsOpenssh`（Windows のホストの値）は、前はどのグループでも
  （switch を持たずに）入れていた。前と同じにするなら、Windows のホストの値ではどの行にも足す（dotfiles-private に登録したホストは全部 on）

#### ホストの要約

ホストがどのグループで、どの道具が on か・その値がどこで決まったか（グループの既定・従う道具・ホストのファイル・dotfiles-private の
`nix/shared/`）を出す（`mkHome` が組み立てたホストに `hostSummary` として足す。`nix/lib/host-summary/`）。

```sh
p=~/ghq/github.com/pollenjp/dotfiles/nix/scripts/private-host.sh
bash $p summary                                  # setup が選ぶホスト (ローカル flake の tmp でも) の要約を端末に出す
bash $p summary --out <無い dir>                  # そのホストのページ (md と図の HTML 版) を <dir>/nix/ に書く (HTML 版をブラウザで開く)
bash $p summaries --private <dotfiles-private の作業ツリー>   # 全ホストのページを docs/hosts/ に書く (--check は違いだけ)
```

- 要約は図の HTML 版にして見る: グループ（`minimum` ⊂ `all`）を入れ子の領域に、道具を箱に（基本の道具は `minimum` の領域の「常に入る」の箱）、
  ホストを「入る道具だけを囲む色の線」に描く。環境（WSL か・Linux か）は図の外に 1 行で出す。グループに入るのにそのマシンで
  効かない道具は細かい点線の箱（–）。タブで「このホスト」「既定（ホストで道具を何も書かなかったとき）」「重ねて比べる」を切り替え、箱を押すと
  option・値・どこで決まったかが出る。HTML 版は 1 ファイルで完結し（外のファイルを読まない）、明るい色と暗い色を OS の設定で選ぶ。
  雛形は `nix/lib/host-summary/` の `page.html`・`page.css`・`page.js`、並び・配置・囲みは node のテスト（`host-summary-page-test`）が見る
- dotfiles-private では `docs/hosts/` に置く: 入口の `README.md`（全ホストの一覧。HTML 版 `html/hosts.html` はタブでホストを替える全ホストの図）、
  Nix のホストの `nix/<ホスト>.md`、Windows のホスト（`win/hosts/<ユーザー>@<PC>.toml`。Windows の runner の値）の `win/<ホスト>.md` と、
  それぞれの `html/<ホスト>.html`。md は短く（ホストの値へのリンク・グループ・HTML 版の跡の行・図に描けない注記）、Notion にも写る
  （dotfiles-private の `docs/` の同期。md の跡の行の位置に HTML 版が埋め込まれる）。どれも生成物で、ホストのファイル（`nix/hosts/` の `.nix`・
  `win/hosts/` の `.toml`）を足す・直すときは同じ PR で `summaries` を流す（`pjp-dotfiles-register-host` skill）。`docs/hosts/` は全部が生成物で、
  作らなくなったページは `summaries` が消す
- dotfiles-private の PR では、CI（workflow `host-summaries`。self-hosted の runner）がホストのファイルの変更を見て dotfiles の main の本体で
  `summaries` を流し、古ければ PR の branch に commit を足す。Nix の無い Windows の AI が出す登録の PR（`pjp-dotfiles-register-win-host` skill）の
  ためで、Nix のある会話の出し忘れも拾う。Notion への写しは CI ではせず、merge の後に docs の同期を流す
- md の 3 行目の「📝 [Notion で開く](…)」の行（Notion に写す道具がページを作ると書く）は、`summaries` が残して書き直し、`--check` と setup は
  外して比べる
- md と HTML 版のリンク先（相対パス・GitHub の blob の URL）は、ホストの名前の空白や記号（`#`・`%` など。`/` と `@` は残す）を `%XX` に
  して書く（Windows のユーザー名の空白は `win/hosts/` のファイル名に入る）。GitHub でも Notion に写す道具でもリンクになり、Notion ではホストのページに
  HTML 版が埋め込まれる。リンクの字は名前のまま
- setup は switch のたびに、この PC のホスト（dotfiles-private に登録したもの）のページ（`docs/hosts/nix/<ホスト>.md` と HTML 版）を作り直して
  clone のものと比べ、違えば・無ければ警告のまとめに 1 件出す（`pjp-dotfiles-register-host` skill の名前と出し直すコマンドつき）。dotfiles-private
  の CI はホストのファイルを変えた PR でしか流れず、本体の変更（グループの表・既定・図の作り）でもページは古くなるため。本体の checkout が upstream より遅れていれば、出し直さずに
  先に本体を進める（`--self-update`）よう出す（古い本体で出し直すと、新しいページを古い形に戻す。出し直すときは dotfiles の origin/main の本体で
  `summaries` を流す）。Windows のホストのページは setup では見ない（`summaries --check` で見る）

### 登録簿に載せずにマシンを足す

dotfiles-private を読めない PC（会社の PC など）や一時的な環境は、`hosts/default.nix` を編集せず `~/dotfiles/flake.nix` に
ホストを足す（git 管理外）。[置き場所](#置き場所)で用意したものがそのまま使える。dotfiles-private を読める PC は、そちらに
登録する（[後述](#dotfiles-private-に登録したホスト)）。**PC の値は、dotfiles-private の登録か、ここに足すホストの 1 か所にだけ書く**
（[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)）。

`setup-local-flake.sh --initial` が書く初期用のホスト `initial` も、ここに足すホストの 1 つ。新しい WSL の PC を登録するまでの
踏み台で、値は WSL と、minimum に足す道具だけ（[前述](#新しい-wsl-の-pc)）。登録しない PC は、値の全部を `tmp` に書く。

```nix
outputs =
  { dotfiles, dotfiles-private, ... }:
  let
    privateHosts = dotfiles.lib.privateHosts dotfiles-private;
  in
  {
    inherit (dotfiles) packages devShells formatter lib;

    homeConfigurations = dotfiles.homeConfigurations // privateHosts // {
      tmp = dotfiles.lib.mkHome {
        username = "pollenjp";
        system = "x86_64-linux";
        group = "minimum";             # 設定グループ (書かなければ minimum。道具は下で足す。後述の「設定グループ」)
        wsl = {
          enable = true;
          windowsUserName = "alice";   # ホスト側 Windows のユーザー名 (例は作り物)
        };
        onePassword.enable = true;
        claude = {
          enable = true;               # Claude Code 一式 (minimum に入らないので足す)
          privateSkills.enable = true; # claude-skills (Dev Tracker の skill がここ)
          devTracker.enable = true;    # Notion Dev Tracker を使う (minimum では使わない)
          notion.profile = "work";
        };
        # mkHome の引数に無い option と、home-manager の設定
        modules = [
          {
            dotfiles.ccPages.enable = true;
            dotfiles.ccPages.port = 7778;
          }
        ];
      };
    };
  };
```

```sh
home-manager switch --flake ~/dotfiles#tmp
```

`dotfiles.homeConfigurations // privateHosts // { ... }` としているので、登録簿のホスト（型と `sandbox`）も同じ場所から引ける。
`~/dotfiles#pollenjp@x86_64-linux` と `~/dotfiles#tmp` が並ぶ。`privateHosts`（`dotfiles.lib.privateHosts dotfiles-private`）は
dotfiles-private に登録したホスト（[後述](#dotfiles-private-に登録したホスト)）。重ね順は登録簿 → dotfiles-private →
このマシンだけのホストで、後ろが勝つ。

#### 足したホストに書く値

値は `mkHome` の引数と `modules` に直に書く。dotfiles の option（`nix/home/options.nix`）は、option の既定より強いだけの
普通の定義なので `mkForce` は要らない（登録簿の型も dotfiles-private のホストも、このホストには当たらない）。書かなかった
option は本体の既定になる。本体の module が既に定義している home-manager の設定（`programs.git.settings.user.email` など）を
差し替えるときだけ、`modules` の中で `lib.mkForce` が要る。雛形の `tmp` の例（コメント）に、よく使う値と説明が並んでいる。
WSL の PC で描いた雛形なら、例の `windowsUserName` にはその PC の Windows のユーザー名が入っている（ほかの値は作り物）。
`setup-local-flake.sh` が描くとき（初回・`--force`・`--initial`）に、`--initial` と同じく `private-host.sh windows-user` で引き、
`/mnt/c/Users/<名前>` があって Nix の文字列に書ける名前だけを入れる（`--initial` なら `initial` と同じ名前）。行はコメントのままで、
雛形の版の印も変わらない。

| 値 | 既定 | 書くマシン |
| --- | --- | --- |
| `group` | `"minimum"` | どの PC も `"minimum"` にして、使う道具 (`claude.enable` など) を足す。道具を全部入れる PC だけ `"all"`（Windows の `all` だけの道具 `windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval`・`windowsVsCode` を外すなら `"almost"`。[設定グループ](#設定グループ)） |
| `devTracker.enable` | `false`（minimum） | Notion Dev Tracker を使うマシン（旧 `claude.devTracker.enable` も後方互換エイリアスあり。[Claude Code の skill を host ごとに止める](#claude-code-の-skill-を-host-ごとに止める)） |
| `notion.profile` | `null` | Notion へ書く skill を使うマシン。`"personal"` / `"work"`（旧 `claude.notion.profile` も後方互換エイリアスあり。[Notion の宛先を host ごとに選ぶ](#notion-の宛先を-host-ごとに選ぶ)） |
| `notion.tokens` | `{}` | Notion を API キーで使うマシン。プロファイルごとに種類（`kind = "integration"` / `"personal"`）と 1Password の参照（`item`。欄まで）を書く。値は書かない（旧 `claude.notion.tokens` も後方互換エイリアスあり。[Notion の API キーの種類を宣言する](#notion-の-api-キーの種類を宣言する)） |
| `agents.gitViaGh.enable` | `true` | gh にログインしないマシンだけ `false`（旧 `claude.gitViaGh.enable` も後方互換エイリアスあり。[Claude のセッションだけ git の設定を変える](#claude-のセッションだけ-git-の設定を変える)・[fetch 系を gh の資格情報で通す](#fetch-系を-gh-の資格情報で通す-git-gh)） |
| `agents.videoOffer.autoStart.enable` | `false` | 解説動画の短尺を聞かずに作り始めたいマシンだけ `true`（旧 `claude.videoOffer.autoStart.enable` も後方互換エイリアスあり。[解説動画を作る場面を知らせるフック](#解説動画を作る場面を知らせるフック)） |
| `agents.heavyJobs.limitPercent` | `70` | 重い処理（動画の書き出し・推論など）に使わせる CPU とメモリの割合（整数 1〜100）を変えたいマシン（旧 `claude.heavyJobs.limitPercent` も後方互換エイリアスあり。[重い処理の資源の上限を host ごとに決める](#重い処理の資源の上限を-host-ごとに決める)） |
| `dotfiles.ccPages.port`（`modules`） | `null`（7777） | 7777 がほかと衝突するマシンだけ（[待ち受けの port を変える](#待ち受けの-port-を変える)） |
| `dotfiles.mq.worker`（`modules`） | `null`（共通の `mq.toml` に従う） | `pjp mq` の release 専用ワーカーを、共通の設定と別の CLI・アカウント・強さで起こしたいマシンだけ（`cli` は要る。`account` は claude で起こすときのアカウントで、どこにも書かなければ素の claude。強さは、書かない・`level`・`model` と `effort` の両方のどれか。[PR の merge と release を 1 本ずつ進める](#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq)） |
| `dotfiles.osCaBundle.enable`（`modules`） | `true` | 証明書の束を OS の信頼ストアに寄せる 4 つの環境変数を入れたくないマシンだけ `false`（[入れる変数を選ぶ](#入れる変数を選ぶ)） |
| `dotfiles.osCaBundle.requestsCaBundle.enable`（`modules`） | `true` | そのうち `REQUESTS_CA_BUNDLE` だけを外したいマシンは `false`（同上） |
| `dotfiles.ntn.keyring`（`modules`） | `null`（触らない） | ntn の token を keychain でなくファイル（`auth.json`）に置くマシンは `false`（[ntn (Notion CLI) の token をファイルに置く](#ntn-notion-cli-の-token-をファイルに置く-keyring)） |
| `dotfiles.herdrCore.enable`（`modules`） | グループ all の Linux なら `true`（minimum では `false`） | herdr-core (hc) を入れる Linux のマシンは `true`（all で入れないなら `false`。releases.herdr.dev から落とせないときに switch を止めないためにも使える。[herdr-core (hc) を Nix で入れる](#herdr-core-hc-を-nix-で入れる)） |
| `dotfiles.herdrApp.enable`（`modules`） | グループ all の Linux で `herdrCore.enable` も `true` なら `true`（minimum では `false`） | herdr-app の窓を開く Linux の desktop のマシンは `true`（`herdrCore.enable` も `true` にする。[herdr-app (Linux) を Nix で入れる](#herdr-app-linux-を-nix-で入れる)） |
| `dotfiles.herdrApp.mods.enable`（`modules`） | `hub.enable` と同じ（グループでは on にならない） | herdr-app を手で使う desktop のマシンで、dotfiles のキーと自作の mod を使うなら `true`（ヘッドレスのサーバーには書かない。[herdr-app (Linux) のキーと mod](#herdr-app-linux-のキーと-mod)） |
| `dotfiles.herdrApp.hub.enable`（`modules`） | `false` | herdr-app のハブ（`~/h`）を持つ desktop のマシンは `true`（`mods.enable` も付いてくる。[herdr-app (Linux) のキーと mod](#herdr-app-linux-のキーと-mod)） |
| `dotfiles.cursorAgent.enable`（`modules`） | `false`（minimum では入れない） | Cursor の CLI（`cursor-agent`）を使うマシンだけ `true`（[`cursor-agent` も mise に置いている理由](#cursor-agent-も-mise-に置いている理由)） |
| `dotfiles.agy.enable`（`modules`） | `false`（minimum では入れない） | Google の Antigravity CLI（`agy`）と `~/.gemini/` のグローバル設定・`agy-git`・略語 `a` を使うマシンだけ `true`（[Antigravity (`agy`) の設定と導入](#antigravity-agy-の設定と導入)） |

- 前の雛形（ADR 007〜026 の版）は、登録簿のホストにも当たる「このマシンだけの設定」（`local`。`dotfiles.lib.hostsWith [ local ]` で
  当てる）を持っていた。今の雛形は持たない: 登録した PC では使われず、登録していない PC の値は足したホストに書けば足りる。
  `local` は登録簿のホストと同じ優先度で入るので、本体が定義済みの値を差し替えるのに `mkForce` が要った。前の雛形のままの
  `~/dotfiles/flake.nix` も評価はできる（本体は `hostsWith` を残している）が、`local` の値は型のホストにしか当たらない。
  移し方は[次の節](#雛形が新しくなったら)
- 雛形が変わっても、既にある `~/dotfiles/flake.nix` は触らない（`--force` で作り直すと、手で足したホストが消える）
- `windowsUserName` を `wsl.onePassword` の下に書いた古い形
  （`wsl.onePassword = { enable = true; windowsUserName = "…"; };`）も動く
  （`wsl.onePassword.windowsUserName` の既定が `wsl.windowsUserName` のため）。ただし
  `wsl.onePassword.enable` は `onePassword.enable` へ改名したので、switch のたびに改名の警告が出る。
  `onePassword.enable = true;` を `wsl` の外へ移す（[ADR 022](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/022_one_password_outside_wsl_20261018T105655JST/README.md)）

`~/dotfiles/setup` のホスト選択（`h`）にもここで足したものが出る。`setup.sh` は
登録簿と `~/dotfiles/flake.nix` の両方から名前を拾うため。
コメントアウトした雛形の例は拾わない。

さらに、ここに足した名前は[**既定の対象ホスト**](#まとめて実行する)になる（dotfiles-private に登録したこの PC のホストより
優先する）。`tmp` のように登録簿と揃っていない名前でも毎回 `h` や `--host` で選び直さなくてよい。複数足したときは
一番上のものが既定になるので、切り替えたいときは行を入れ替える。

生成される雛形にはこの例がコメントで入っている。`lib.mkHome` を公開しているのは
このためで、引数は[登録簿](#マシン登録簿-hostsdefaultnix)と同じ。

#### 雛形が新しくなったら

`setup-local-flake.sh` は雛形の先頭のコメントに**雛形の版の印**（`# 雛形の版: <8 桁の 16 進>`）を書く。印は
heredoc の原文（展開する前）の cksum で、雛形を直すと変わる（[ADR 024](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/024_local_flake_template_migrate_20261020T120111JST/README.md)）。
印が今の雛形と違うと（印の無い、印を入れる前の雛形も）、setup が知らせる。

| いつ | どこに |
| --- | --- |
| `--update` などの手順が通ったとき | 残りの手作業 |
| `--steps local-flake` を流したとき | `setup-local-flake.sh` の警告（最後の警告のまとめにも載る） |
| switch が落ちたとき | 失敗の案内のあと（本体で option が削除・改名されると、旧い `local` のままでは評価が止まる） |

値（手で足したホスト・手で書いた module・前の雛形の `local` の option）を引き継いで今の雛形へ移すのは
[`local-flake-migrate.sh`](./scripts/local-flake-migrate.sh)。コーディングエージェントに任せるなら
`pjp-dotfiles-apply-all` skill の [`references/local-flake-migrate.md`](./files/claude/skills/pjp-dotfiles-apply-all/references/local-flake-migrate.md) の手順（差分を見せて確認を取ってから書く。skill は明示呼び出し専用なので、setup の知らせもこのファイルのパスを出す）。

```sh
m=~/ghq/github.com/pollenjp/dotfiles/nix/scripts/local-flake-migrate.sh
w=$(mktemp -d)               # 作業場所 (共有の /tmp に決まった名前で作らない)
$m status                    # 印が今の雛形と同じか
$m prepare --out "$w"        # 元の雛形を決めて 3-way merge し、$w/new/flake.nix を作る
$m compare "$w"              # 旧い flake と移した flake で、全ホストの drvPath を比べる
diff -u ~/dotfiles/flake.nix "$w/new/flake.nix"
$m apply "$w"                # flake.nix.bak-<日時> と flake.lock.bak-<日時> に退避してから書く
```

- 先に本体を新しくしておく（新しい雛形の option が旧い本体に無いと、評価が止まる）
- 旧 herdr をやめた版（雛形の `tmp` の例と `--initial` の `initial` から `dotfiles.herdr.enable`・`dotfiles.herdr.hub.enable` の行を外した）へ
  移すとき: 手元の `tmp`・`initial` にこの行があれば消す（`dotfiles.herdr.enable` を残すと、switch のたびに「はやめました」の警告が出る）。
  わけと、ほかに消えるものは[旧 herdr をやめた](#旧-herdr-をやめた)
- WSL から `win/` を配る仕組みをやめた版（雛形の `tmp` の例と `--initial` の `initial` から `wsl.windowsFiles` の行を外した）へ移すとき:
  手元の `tmp`・`initial` にこの行があれば消す（残すと、switch のたびに「はやめました」の警告が出る）。Windows の道具は Windows の
  runner のホストの値の `[tools]` に書く（[Windows 側のファイルを配る](#windows-側のファイルを配る)）
- 設定グループの既定が `personal` から `minimum` に替わった版（[ADR 109](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/109_host_groups_minimum_all_20261126T113247JST/README.md)。
  雛形の版の印 `4f170c76`）へ移すとき: グループを書いていない手元の `tmp` は、本体を新しくした時点で `minimum` に縮む（Claude Code・herdr-core などが
  世代から外れる）。compare は旧い flake と移した flake を同じ本体で比べるので、この縮みは違いに出ない。今の道具を保つには、`tmp` に
  `group = "minimum";` と前の既定の道具の行を書く（雛形の `tmp` の例と同じ行。[前のグループから移す](#前のグループから移す)）。
  `group = "personal"`・`"company"`・`"client"` を書いた `tmp` は評価が止まるので、同じく書き直す。前の版の `--initial` が書いた `initial`
  （登録の途中の PC）は、`~/dotfiles/setup-local-flake.sh --force --initial` で今の `initial` に作り直す（[前のグループから移す](#前のグループから移す)）
- `local` を持つ前の雛形から今の雛形（[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)）へ移すと、`local` の塊が消える。dotfiles-private に登録した PC
  （登録の仕上げで `local` を雛形の既定に戻してある）は衝突なく移る。`local` に値が残っていれば、塊ごと衝突として残るので、
  値を dotfiles-private の登録か足したホスト（`tmp`）へ移してから、雛形どおりに消す。移したあとは型のホストに `local` の値が
  当たらなくなるので、compare は型のホストの違い（Notion の宛先など）を出す（setup の対象でなければ受け入れてよい）
- dotfiles-private の入力（[前述](#dotfiles-private-に登録したホスト)）も移す。今の雛形は clone の `nix/` があればそこを、無ければ本体の
  stub を指すので、clone ができたあとは印が同じでも `status` が 1 になり、`prepare` がその 1 行を指し直す。移したあと、この PC を
  登録したホストが dotfiles-private から足されるなら、`compare` はそれを違いとして出す（setup の選ぶホストが変わる）
- 元の雛形は印の版。印が無ければ `setup-local-flake.sh` の履歴の各版を描き（古い版の script は実行しない）、
  旧いファイルとの差分が最も小さい版。`--base <rev>` で選び直せる
- 片側が元の行の前後に足しただけの衝突（コメントを外した行の直後に雛形が節を足した、など）は自動で解く。
  残った衝突は diff3 の印のまま `new/flake.nix` に残る
- WSL の PC で描いた雛形の `tmp` の例の `windowsUserName`（その PC の名前）は、`prepare` が元の雛形と今の雛形の例にも同じ名前を
  入れてから merge するので、今の雛形が例の行の隣を直しても衝突にならずに残る（`base.nix`・`template.nix` にも入る）。例が元の雛形の
  作り物の名前のままなら入れず、今の雛形の作り物の名前になる
- compare は評価用の写しで lock を張り直して評価する（1 回 20〜60 秒）。drvPath が全部同じなら home-manager の
  世代の中身は変わらないので、switch は要らない。違えば `config.dotfiles` の違いを出す。setup が文字列から拾う
  ホストの並び（一番上が既定の対象）も比べる。検証専用の `sandbox` は比べない（setup も対象にしない。前の雛形の
  `local` は、登録簿の `sandbox` が持つ値とぶつかって落ちる）
- ホストごとに評価するので、一部のホストで評価が落ちても、ほかのホストは比べる。両方で落ちるホストは比べずにそう
  出す。旧い flake でだけ落ちるホストがある（本体で option が消えた・`local` が登録簿の値とぶつかる、など）なら
  compare が 3 で終わり、そのホストを評価し直した原因のエラーを出す。評価が通るだけの直しを当てた基準を作り、
  `compare <作業場所> --baseline <dir>` で比べ直す
- apply は、prepare のあとに `~/dotfiles/flake.nix` が書き換わった・衝突の印が残る・今の中身で compare を流して
  いない、なら書かない。compare が同じでない（`--baseline` で比べたときも）なら `--accept-changes` が要る

#### なぜリポジトリの中に置かないのか

`hosts/local.nix` を gitignore して置く手も考えられるが、**見えるかどうかが
flake の指し方で変わる**ので採らない。

| 指し方 | 解決方法 | 追跡していないファイル |
| --- | --- | --- |
| `--flake <repo>/nix` | git リポジトリ内のパスなので **git 解決** | 見えない |
| `--flake ~/dotfiles`（`path:` 経由） | ディレクトリをそのまま複製 | 見える |

同じ定義が経路によって在ったり無かったりするうえ、CI は前者なので手元だけ通る。
`~/dotfiles` は git 管理外なので、この食い違いが起きない。

なお後者の性質のおかげで、**本体を編集したら commit しなくてもそのまま試せる**
（ただし `~/dotfiles/flake.lock` の張り直しが要る。[後述](#ローカル-flake-の-lock-も張り直す)）。
その代わり commit 忘れは CI で出る。

#### 使い捨ての 1 回きり

ファイルを残したくなければ `--impure` で直接組み立てる。

```sh
nix build --impure --expr '
  ((builtins.getFlake "path:'"${HOME}"'/ghq/github.com/pollenjp/dotfiles/nix").lib.mkHome {
    username = "tmp";
    system = "x86_64-linux";
    wsl.enable = true;
  }).activationPackage' -o /tmp/hm
/tmp/hm/activate
```

### dotfiles-private に登録したホスト

実機（その PC の値の全部を持つホスト）は、private な [pollenjp/dotfiles-private](https://github.com/pollenjp/dotfiles-private) の
`nix/hosts/<user>@<hostname>.nix` に 1 PC 1 ファイルで置ける（[ADR 026](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/026_dotfiles_private_hosts_20261020T215857JST/README.md)）。
登録した PC では、`~/dotfiles/setup --update` が `--host` なしでそのホストを選ぶ。値は git（private）に残るので、雛形が新しくなっても
PC ごとに移さなくてよい。

```
dotfiles-private/
└── nix/
    ├── hosts/
    │   └── <user>@<hostname>.nix    ファイル名から .nix を除いたものがホストの名前
    └── shared/
        └── <名前>.nix               登録した全ホストに足す home-manager の module (無くてよい)
```

中身は[登録簿](#マシン登録簿-hostsdefaultnix)の 1 エントリと同じ形で、`mkHome` を受け取って呼ぶ関数にする。その PC の値は全部
このファイルに書く（`group`・`claude.*`・`wsl.*`・`onePassword.*` は `mkHome` の引数、ほかの `dotfiles.*` は `modules`。前の雛形の
`local` に書いていた値も）。グループは `group = "minimum";` にし、使う道具を 1 つずつ足す（Claude Code・claude-skills・Dev Tracker・herdr-core
など。[設定グループ](#設定グループ)）。

```nix
# 例 (値は作り物)
{ mkHome, ... }:
mkHome {
  username = "alice";
  system = "x86_64-linux";
  group = "minimum";
  claude.enable = true;
  privateSkills.enable = true;
  devTracker.enable = true;
  notion.profile = "work";
  modules = [
    {
      dotfiles.ccPages.enable = true;
      dotfiles.ccPages.port = 7801;
    }
  ];
}
```

#### 読み方

- ローカル flake の雛形が clone の `nix/` を 2 つ目の `path:` の入力（`inputs.dotfiles-private`。`flake = false`）に取り、
  本体の `dotfiles.lib.privateHosts` が `hosts/*.nix` からホストを組み立てる。本体の flake は dotfiles-private を input に持たない
  （public の lock に private の rev を残さない。ADR 015 / 016）
- **ローカル flake の値は当たらない。** 素の `mkHome` で組むので、ファイルがその PC の値の全部を持つ（前の雛形の `local` も当たらない）
- **`shared/*.nix` は登録した全ホストに足す。** home-manager の module（`{ dotfiles.… = …; }` の形）を、各ホストのファイルが
  `mkHome` に渡す `modules` の前に足す（ファイル名の順）。脆弱性への対応（[mise の遅延の上書き](#遅延-minimum_release_age-を期間付きで緩める)）
  のように、登録した全 PC に効かせたい値を 1 か所に書くため。list の option はホストのファイルの値とつながる（順は module system が
  決める）。list でない option に両方で違う値を書くと評価が止まるので、片方を `lib.mkDefault` にする。拾い方は `hosts/` と同じ
  （`.nix` で終わり、`.` で始まらないファイル）。`shared/` が無ければ何も足さない。`~/dotfiles/flake.nix` に足したホスト（`tmp`）と
  登録簿の型には足さない
- **`shared/` に書く option は、全 PC の本体が持つものだけにする。** `--update` は dotfiles-private を取るが本体は進めない
  （`--self-update` は別）ので、本体の新しい option を `shared/` に書くと、本体が古い PC の switch が「option が無い」で止まる
  （ホストのファイルと違って全 PC に効く）。新しい option なら本体を先に merge し、各 PC で `--self-update --update` してから書く
- 重ね順は登録簿 → dotfiles-private → `~/dotfiles/flake.nix` に足したホスト（後ろが勝つ）。登録簿と同じ名前なら dotfiles-private が勝つ
- 読むのは `nix/` の下だけで、中身は誰でも読める `/nix/store` に入る（`ssh/` や辞書は入らない）。秘密（API キー・トークン）は置かない
  （[`~/.config/pjp/env`](#マシンローカルの環境変数-configpjpenv)）
- 雛形を書いたときに clone の `nix/` が無かったマシン（dotfiles-private を取れない会社の PC・clone する前の新しい PC）は、入力が本体の
  空の stub（`nix/private-stub`）を指す。clone ができたら、[値を引き継いで今の雛形へ移す](#雛形が新しくなったら)ときに
  clone の `nix/` へ指し直る（`local-flake-migrate.sh status` は、印が同じでも入力が違えば知らせる）
- 本体と同じく narHash で lock される。setup は switch の前に、`path:` の入力のうち合っていないものをまとめて張り直す
  （[後述](#ローカル-flake-の-lock-も張り直す)）

#### setup が選ぶ

この PC の名前は `<user>@<短い hostname>`（user は `$USER`、hostname は macOS なら `LocalHostName`、ほかは `uname -n` の最初の `.` まで）。
clone に `nix/hosts/<その名前>.nix` があり、ローカル flake がその clone の `nix/` を読んでいれば、`--host` が無くてもそのホストを選ぶ
（[決める順](#まとめて実行する)）。名前と clone の場所を決めるのは `nix/scripts/private-host.sh` だけ（`name`・`dir`）。

```sh
~/dotfiles/setup --which-host        # <user>@<hostname><TAB>private のように、選ぶホストと決め方を出す
```

| 起きていること | setup の知らせ |
| --- | --- |
| clone にこの PC のファイルがあるのに、ローカル flake が読んでいない（入力が無い・stub を指す） | `--host` なしで switch を選べば、手順を流す前に止まって直し方（`local-flake-migrate.sh prepare`）とそれまでの当て方（`--host <型>`）を出す。止まらないとき（`--host` で当てた・switch を選ばない）は残りの手作業に直し方 |
| `--host`・`DOTFILES_HOST`・`h` で、この PC を登録した名前と違うホストを選んだ | 警告（止めない。明示した方で当てる。値は登録したファイルではなく、そのホストの定義（前の雛形なら `local` も）から来る） |
| ローカル flake の dotfiles-private の入力の指す先が無い（clone を消した・動かした） | 警告（clone し直すか、指し直す） |

「既存マシン更新」と「新しいマシン適用」は、dotfiles-private を switch の前に取る（手順 2.4 `private-fetch`）。値を直して push すれば、
`--update` 1 回でその値で switch する。clone が無ければ何もせず、switch のあとの `bootstrap-dotfiles-private` が clone する。

#### 登録する

その PC で Claude Code に `pjp-dotfiles-register-host` skill を使わせる。調べる → 下書きの確認 → dotfiles-private の branch に書く →
比べる → PR → merge 後にローカル flake を今の雛形へ移す、の順で、書く前に確認を取る。決まった処理は `nix/scripts/private-host.sh`:

```sh
p=~/ghq/github.com/pollenjp/dotfiles/nix/scripts/private-host.sh
bash $p inspect                                          # この PC・登録の有無・今の世代と一致するホスト (元にするホストの候補)
bash $p draft --base <ホスト>                             # 元のホスト (前の雛形なら + local) から nix/hosts/<名前>.nix の下書きを描く (stdout)
bash $p compare --base <ホスト> --private <作業ツリー>     # 旧い形と登録したホストを同じ本体・同じ lock で評価し、drvPath を比べる (shared/ を外しても比べる)
bash $p summaries --private <作業ツリー>                   # 全ホストの要約 (docs/hosts/ のページ) を書き直す (同じ PR に入れる)
```

- `draft` は元のホストの `options.dotfiles` を歩き、option の既定より強い定義を持つ値を描く（既定と同じ値を明示した行も描く）。
  前の雛形の `local` の dotfiles の外の行（`programs.git…` など）は描かず、下書きの頭のコメントで知らせる
- 型を元にする（新しい PC）と、下書きは `username`・`system` だけになる。WSL の値（`wsl`・`onePassword`）・Dev Tracker
  （`devTracker.enable = true`）など、その PC で要る値を足す（`compare` は足した分だけ違う）
- 元にするホストが公開の登録簿から消えた PC（`pollenjp@wsl` などで当てていた PC。[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)）は、消す前の本体を
  `git archive` で写して `--nix-dir` に渡し、draft・compare する（手順は `pjp-dotfiles-register-host` skill）
- `compare` が 0 なら、ホストのファイルは元のホストの値を全部写せている（drvPath が同じなら、この登録で home-manager の世代の中身は
  変わらない。`shared/` の値だけ違うときも 0 で、世代は `shared/` の値の分だけ変わる。下の項目）。今の世代との一致は参考として
  出すだけ（本体を進めると、skill を 1 つ足しただけでも世代が変わる）
- dotfiles-private の `nix/shared/` の値は、登録した全ホストに足す値で、ホストのファイルの外にある（[ADR 031](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/031_register_host_compare_shared_20261023T025916JST/README.md)）。
  作業ツリーの `nix/shared/` に module があると、`compare` は新しい形を `shared/` を外しても評価し、それが旧い形と同じなら
  「同じ (shared/ の値だけ違う)」で 0 を返す。`shared/` が足す値（`mise.releaseAgeOverrides: [] → [{…}]` など。元のホストが型・`tmp`
  なら、登録で増える値）は、ホストのファイルの違いと分けて出す。`shared/` を足した形が評価できなければ 4（list でない option を
  両方に書いた、など）
- 元のホストが dotfiles-private に登録したホスト（値を直す・merge のあとに clone と比べ直す）なら、そのホストにもローカル flake の読む
  `shared/` が当たっているので、`draft` と `compare` の旧い形は `shared/` を外して評価する（下書きに `shared/` の値を描かない。違いは
  ホストのファイルどうし）。`compare` は clone と作業ツリーの `shared/` が同じかをファイルで比べて出す（同じでホストのファイルも同じ
  なら、0 で「世代の中身は変わらない」）。外すのは dotfiles-private の `nix/` の写しで、clone には書かない
- merge のあと、ローカル flake を今の雛形へ移し（dotfiles-private の入力が clone の `nix/` を指す）、登録したファイルへ移した値を
  ローカル flake から外す（前の雛形の `local` の値・足していた `tmp`）。移したあとの `local-flake-migrate.sh compare` は、この PC の
  ホストが dotfiles-private から足されることを「違い」として出す（setup の選ぶホストが変わるため。受け入れるなら
  `apply --accept-changes`）。ローカル flake が既に今の雛形で clone を読んでいれば、`prepare` は「移すものはありません」になるので、
  `prepare --always` で作業場所を作って直す

#### 値を一時的に試す

登録した PC ではローカル flake の値が当たらないので、dotfiles-private の作業ツリーのファイルを直して `~/dotfiles/setup --update` する
（`path:` の入力は commit していない変更も見える。git status に残るので戻し忘れにも気づける。ただし、そのまま `--update` すると
`private-fetch` は未コミットの変更があるので取得を飛ばす）。

## 日常運用

```sh
# 何が配置されるかを $HOME に触れず確認する
nix build ~/dotfiles#homeConfigurations.'"<ホスト>"'.activationPackage -o /tmp/hm
find -L /tmp/hm/home-files -mindepth 1 -maxdepth 3   # home-files は symlink なので -L 必須

# 適用 (既存ファイルは .bak へ退避。setup なら --backup=bak / メニューの b)
home-manager switch --flake ~/dotfiles#<ホスト> -b bak

# 世代一覧とロールバック
home-manager generations
/nix/store/<older>-home-manager-generation/activate

# 本体を最新にしてから適用 (git pull -> switch)
~/dotfiles/setup --self-update --update

# 依存も更新してから適用 (nix flake update -> switch。lock は確認後に commit する)
~/dotfiles/setup --flake-update --update

# setup を通さない場合 (本体の flake.lock を触るのでリポジトリ側を指す)
nix flake update --flake ~/ghq/github.com/pollenjp/dotfiles/nix
```

> ⚠️ `-b bak` は `<file>.bak` が既に存在すると失敗する。リトライ時は古い `.bak` を先に消すこと。

### 使わなくなったデータの定期削除

`dotfiles.cleanup.enable` (既定で有効) のマシンでは、週 1 回 (systemd の weekly = 月曜 0:00) に
次の 2 つが走る (`nix/home/modules/cleanup.nix`)。マシンを止めていて逃した回は、次に起動したときに走る。

| timer | すること |
| --- | --- |
| `nix-gc.timer` | `nix-collect-garbage --delete-older-than 14d` (home-manager の `nix.gc`)。14 日より古い世代を消してから、どこからも辿れない store path を消す |
| `mise-prune.timer` | `mise prune --yes` と、mise の `downloads/` に残った 7 日より古いアーカイブの削除 |

```sh
systemctl --user list-timers nix-gc.timer mise-prune.timer   # 次に走る時刻
journalctl --user -u nix-gc.service -u mise-prune.service    # 走った結果
systemctl --user start nix-gc.service mise-prune.service     # 今すぐ走らせる
```

darwin では同じものが launchd の agent (`org.nix-community.home.nix-gc` / `org.nix-community.home.mise-prune`) で動く。

- 14 日より古い世代へは、ロールバックできなくなる
- root を張っていない devShell や `nix build` の結果も消え、次に使うときは取り直し (手元でビルドするものは再ビルド) になる。残したい devShell は `nix develop --profile <パス>` で root を張っておく。direnv の `use flake` で入る devShell は、nix-direnv が root を張るので残る ([後述](#direnv))
- mise は、使ったことのある設定ファイルのどれもが指していない版を消す。プロジェクトの `mise.toml` が固定している版は残る
- WSL では、消しても `ext4.vhdx` は縮まない。C: の空きにするには、`wsl --shutdown` してから管理者の PowerShell で `Optimize-VHD -Path <ext4.vhdx> -Mode Full` を打つ
- 止めたいマシンは、そのホストの `modules`（dotfiles-private に登録したファイルか、`~/dotfiles/flake.nix` に足したホスト）で
  `dotfiles.cleanup.enable = false;` にする

## 管理対象のファイル

| 配置先 | 実体 |
| --- | --- |
| `~/.config/starship.toml` | `nix/files/starship.toml` (Windows へも `win/manifest.toml` の `base = "nix"` で `%USERPROFILE%\.config\starship.toml` に配る。Windows の starship 本体と `$PROFILE` の init の 1 行は Windows の runner が入れる。[`win/README.md`「starship」](../win/README.md#starship)) |
| `~/.config/nvim/init.vim` | `nix/files/nvim/init.vim` |
| `~/.config/tmux/interactive_shell.tmux.conf` | `nix/files/tmux/interactive_shell.tmux.conf` |
| `~/.tmux.conf` | `nix/files/tmux/home.tmux.conf` |
| `~/.screenrc` | `nix/files/screenrc` |
| `~/.vimrc` | `nix/files/vim/vimrc` |
| `~/.vim/{common,clipboard}.vim` | `nix/files/vim/` |
| `~/.config/git/config` | `nix/home/modules/git.nix` (生成。どの OS でも同じにする値は `git.toml`。[後述](#git-について)) |
| `~/.config/git/ignore` | 同上 (`programs.git.ignores`。中身は `git.toml` の `ignores`) |
| `~/.ssh/config` | `nix/home/modules/ssh.nix` (生成。Include の骨組みだけ。[後述](#ssh-について)) |
| `~/.config/direnv/direnv.toml`・`~/.config/direnv/lib/hm-nix-direnv.sh` | `nix/home/modules/direnv.nix` (生成。lib は nix-direnv の direnvrc。[後述](#direnv)) |
| `~/.config/uv/uv.toml` | `nix/home/modules/python.nix` (生成。`programs.uv` の settings。uv 本体は入れない。[後述](#python3-と-uv)) |
| `~/.local/bin/ssh` | `nix/files/bin/ssh-wsl.sh` (WSL + 1Password のマシンだけ。SSH の中継を使うマシン (`dotfiles.opReason.sshRelay.enable`) は `nix/files/bin/ssh-wsl-op-reason.sh`。[後述](#wsl-では-ssh-自体を-windows-側に差し替える)) |
| `~/.local/bin/ssh-add` | `nix/files/bin/ssh-add-wsl.sh` (同上) |
| `pjp-who-is-asking` (PATH) | `nix/pkgs/pjp-who-is-asking/` (WSL のマシンだけ。[後述](#wsl-の-exe-の起動を常時記録する)) |
| `pjp-exe-exec-trace` (PATH) | `nix/pkgs/pjp-exe-exec-trace/` (`wsl.exeExecTrace.enable` のマシンだけ。同上) |
| `xdg-open` (PATH) | `nix/pkgs/pjp-wsl-xdg-open/` (WSL のマシンだけ。[後述](#wsl-の-xdg-open)) |
| `op`・`op-reason`・`op-reason-log` (PATH) | `nix/pkgs/op-reason/` (WSL + 1Password のマシンだけ。自作の OSS の op-reason の Release を版と SHA-256 で固定したものを、`nix/home/modules/op-reason.nix` が包む。[後述](#wsl-の-op-を理由つきで呼ぶ-1password-cli)) |
| `~/.config/fish/completions/op.fish`・`op-reason.fish` | `nix/pkgs/op-reason/` (上の `op` があるマシンだけ。op-reason が出した、op を呼ばない補完。同上) |
| `~/.local/state/dotfiles/op-reason.json` | `nix/home/modules/op-reason.nix` (生成。上の `op` があるマシンか。hook・`pjp-op-env`・`pjp-op-ref` が読む。[後述](#opexe-の直打ちを止め承認の拒否のあとは問いを出させるフック)) |
| `~/.config/op-reason/hook.json` | `nix/files/op-reason/hook.json` (上の `op` があるマシンだけ。op-reason の SSH の理由の hook の設定。[後述](#ssh-の呼び出しに理由を付けるフック)) |
| `ask-reason` (PATH) | `nix/pkgs/ask-reason/` (`dotfiles.askReason.enable` の WSL だけ。既定は all の WSL。自作の OSS の ask-reason の Release を版と SHA-256 で固定したものを、`nix/home/modules/ask-reason.nix` が包む。[後述](#ask-reason)) |
| `~/.local/share/dotfiles/hooks/ask-reason` | `nix/home/modules/ask-reason.nix` (上の `ask-reason` があるマシンだけ。activation が置くふつうのファイルで、home-manager の世代に属さず、off にしても消さない。ask-reason の hook の入口。[後述](#hook)) |
| `~/.local/state/dotfiles/ask-reason.json` | `nix/home/modules/ask-reason.nix` (生成。ask-reason の hook を登録するかと、dotfiles が置く hook の command。setup がこれに従って hook を足す・外す。[後述](#hook)) |
| `~/.config/ask-reason/rules.json` | `nix/files/ask-reason/rules.json` (上の `ask-reason` があるマシンだけ。Playwright Extension 接続許可の 2 段階承認などの追加の規則。Windows へも `win/manifest.toml` の `base = "nix"` で `%LOCALAPPDATA%\ask-reason\rules.json` に配る。[後述](#表示の言語と規則)) |
| `pjp-pr-diff` (PATH) | `nix/pkgs/pjp-pr-diff/` (全ホスト。[後述](#pr-の差分からファイルを選んで見る-pjp-pr-diff)) |
| `pjp-ghq-pull` (PATH) | `nix/pkgs/pjp-ghq-pull/` (全ホスト。Rust。[後述](#ghq-の-repo-をまとめて最新にする-pjp-ghq-pull)) |
| `agent-selector` (PATH) | `nix/pkgs/agent-selector/` (`claude.enable`・`agy.enable`・`codex.enable` のいずれかが on のマシン。Rust。略語は `c`・`cs`・`a`・`x` と `*-selector`。[後述](#コマンドと-option-を矢印キーで選んで起こす-agent-selector)) |
| `ntn` (PATH) | `nix/pkgs/ntn/` (全ホスト。Notion の CLI の公式の配布物を版と sha256 で固定したもの。[後述](#ntn-notion-cli-を-nix-で入れる)) |
| `herdr-core`・`hc` (PATH)・`~/.local/bin/herdr-core`・`~/.local/bin/hc` | `nix/pkgs/herdr-core/` (`dotfiles.herdrCore.enable` のマシン。既定は `all` の Linux のホストで on。公式の Linux 版を Windows と同じ版と sha256 で固定したもの。`bin/` は core を立てたシェルに固有の env (旧 herdr の pane の印・`RUSTUP_TOOLCHAIN`) を外して本物を起こす包みで、`~/.local/bin` のものは同じ包みへのリンク。[後述](#herdr-core-hc-を-nix-で入れる)) |
| `herdr-app` (PATH)・アプリの一覧の `Herdr` (`share/applications/herdr-app.desktop`) | `nix/pkgs/herdr-app/` (`dotfiles.herdrApp.enable` のマシン。公式の Linux 版を Windows と同じ版と sha256 で固定し、autoPatchelfHook で NixOS で起きるようにしたもの。`bin/` は自己更新の取得元を固定した版だけのフィードにする包み。[後述](#herdr-app-linux-を-nix-で入れる)) |
| `~/.claude/skills/hc/SKILL.md` | `nix/pkgs/herdr-core/claude-skill.nix` (生成。同じ package の `hc --skill` に `claude-skill-head.md` の frontmatter を足したもの。`dotfiles.herdrCore.enable` のマシン。[後述](#hc-の-skill-claudeskillshc)) |
| `pjp`・`pjp-hub`・`pjp-child`・`pjp-mark`・`pjp-pack`・`pjp-render`・`pjp-mq`・`pjp-agent` (PATH) | `nix/pkgs/pjp-tools/` (`dotfiles.herdrCore.enable`・`dotfiles.privateSkills.enable`・`claude.enable`・`agy.enable`・`codex.enable` のどれかが on のマシン。Rust。ハブと子の道具・merge と release の中央調停・skill と共通指示の render と入口。[後述](#ハブと子の道具-pjp-tools)) |
| `~/.config/pjp/child-rules.md`・`~/.local/state/pjp/child-rules-sync/` | `nix/scripts/bootstrap-child-rules.sh` (`nix/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md` を `pjp child rules sync` で配ったもの。手で書き換えてよいファイルで、Nix 管理ではない。`dotfiles.herdrCore.enable` のマシン。[後述](#子の運用ルールの既定-child-rulesmd)) |
| `~/.config/pjp/mq.toml`・`~/.local/state/dotfiles/mq-config.template-sha256` | `nix/scripts/bootstrap-mq-config.sh` (dotfiles-private に `pjp/mq.toml` があれば symlink で張り、アクセスできないホストでは `nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml` を手元の変更を残して置く。Nix 管理ではない。全ホスト。[後述](#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq)) |
| `~/.config/pjp/mq.host.toml`・`~/.local/state/dotfiles/mq.host.toml` | `dotfiles.mq.worker` を書いたマシンだけ。後者は `nix/home/modules/pjp-tools.nix` が生成し、前者は `nix/scripts/bootstrap-mq-config.sh` がそこへ symlink で張る（宣言が無くなれば外す。手で書いたファイルは残す。[後述](#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq)） |
| `~/.claude/skills/pjp-hc-hub` などハブと子の土台の skill・`~/.local/state/dotfiles/claude-base-skills.tsv` | `nix/files/claude/skills/` と `nix/home/modules/claude.nix` (`nix/lib/groups.nix` の `skills` の表の道具のマシン。claude-skills を使うマシンは張らずに tsv に書き、`bootstrap-claude-skills.sh` が張る。[後述](#ハブと子の土台の-skillclaude-skills-に同じ名前がある間は譲る)) |
| `~/.claude/skills/<名前>/`・`~/.gemini/config/skills/<名前>/`・`~/.codex/skills/<名前>/` のうち agent-skills の skill（`pjp-drawio` など）・`~/.local/state/dotfiles/agent-skills-dir`・`<エージェント>-agent-skills.deployed.json` | `nix/scripts/bootstrap-agent-skills.sh` (public な agent-skills の clone から実体展開したもの。Nix 管理ではない。`claude.enable`・`agy.enable`・`codex.enable` のマシン。[後述](#公開の-skill-置き場-agent-skills)) |
| `~/.cargo/bin/pjp-skills` | `nix/scripts/bootstrap-pjp.sh` (agent-skills-private の `crates/pjp-shim` を使い捨ての root に `cargo install` して、`pjp-skills` の名前で置いたもの。Nix 管理ではない。`dotfiles.privateSkills.enable` のマシン。前の手順が入れた `~/.cargo/bin/pjp` は外す。[後述](#claude-skills-の-rust-の道具-shim-の-pjp)) |
| `~/.local/share/dotfiles/systemd/dotfiles-exe-exec-trace.service` | `nix/home/modules/exe-exec-trace.nix` (生成。`/etc` へは setup の手順が入れる。[後述](#wsl-の-exe-の起動を常時記録する)) |
| `~/.local/share/dotfiles/systemd/dotfiles-wsl-mtu-guard.service` | `nix/home/modules/wsl-mtu-guard.nix` (生成。`wsl.mtuGuard.enable` のマシンだけ。`/etc` へは setup の手順が入れる。[後述](#wsl-の-eth0-の-mtu-を上限まで下げ続ける)) |
| `~/.config/systemd/user/{nix-gc,mise-prune}.{service,timer}` | `nix/home/modules/cleanup.nix` (生成。`dotfiles.cleanup.enable` のマシンだけ。[前述](#使わなくなったデータの定期削除)) |
| `~/.local/state/dotfiles/mise-release-age.json` | `nix/home/modules/mise-release-age.nix` (生成。`dotfiles.mise.*` の値。`bootstrap-mise.sh` が読んで `~/.config/mise/config.toml` に書く。[後述](#遅延-minimum_release_age-を期間付きで緩める)) |
| `~/.local/state/dotfiles/cursor-agent.json` | `nix/home/modules/cursor-agent.nix` (生成。`dotfiles.cursorAgent.enable` の値。`bootstrap-mise.sh` が読み、on なら `~/.config/mise/conf.d/dotfiles-cursor-agent.toml` に版を指した宣言を書く。宣言は home-manager の管理ではない。[後述](#cursor-agent-も-mise-に置いている理由)) |
| `~/.local/state/dotfiles/ntn.json` | `nix/home/modules/ntn.nix` (生成。`dotfiles.ntn.keyring` の値。`bootstrap-ntn.sh` が読んで ntn の `config.json` の `keyring` に書く。[後述](#ntn-notion-cli-の-token-をファイルに置く-keyring)) |
| `~/.config/systemd/user/cc-pages.service` | `nix/home/modules/cc-pages.nix` (生成。バイナリの `~/bin/cc-pages` は `bootstrap-cc-pages.sh` が置く。[後述](#長い応答を読む-web-ビューア-cc-pages)) |
| `~/.config/cc-pages/config.toml` | 同上 (生成。`dotfiles.ccPages.port` を選んだマシンだけ。[後述](#待ち受けの-port-を変える)) |
| `~/.config/systemd/user/t3code.service`・`~/.local/bin/t3` | `nix/home/modules/t3-code.nix` (生成。t3 が書くものと同じ中身。`dotfiles.t3Code.enable` のマシンだけ。[後述](#t3-code)) |

複製時に `~/dotfiles/...` への参照を書き換えている（store 管理では解決できないため）。

| 元の記述 | 書き換え後 |
| --- | --- |
| `source ~/dotfiles/vim_common/common.vim` | `source ~/.vim/common.vim` |
| `source-file ~/dotfiles/tmux/home.tmux.conf` | `source-file ~/.tmux.conf` |

## Windows 側のファイルを配る

Windows 側のアプリとその設定（Orca のキーバインド・PowerShell の共有設定・Google 日本語入力・Windows Terminal など）は repo 直下の
[`win/`](../win/README.md) に置き、Windows の runner（PowerShell の `dotfiles apply`）が配る・入れる。WSL の setup は Windows に触らない。
何をどう配るか・Windows の道具の on/off（dotfiles-private の `win/hosts/*.toml` の `[tools] windowsXxx`）は [`win/README.md`](../win/README.md) に書く。

前は WSL の setup が `/mnt/c` 越しに配っていた（`dotfiles.wsl.windowsFiles.*` と `bootstrap-windows-*.sh`）が、やめた。Nix の
`dotfiles.wsl.windowsFiles` は書いても何もせず、消すよう警告が出る。前にそこへ書いていた道具は、Windows のホストの値の `[tools]` に書く
（`windowsFiles.claudeCode.enable` は `windowsClaudeCode`、`windowsFiles.herdr.enable` は `windowsHerdr` など。名前の一覧は
[`groups.md`](groups.md)）。`dotfiles.wsl.windowsUserName` は残る（1Password の op-ssh-sign のパスに使う）。

**`win/` は home-manager からは読まない。** ローカル flake は本体を `path:<repo>/nix` で
読むので、その評価から repo 直下は見えない（`/nix/store/win/...` への access が
forbidden になる）。CI の `nix flake check ./nix` は `git+file` になって見えてしまうので、
CI では通るのにマシン上の switch で落ちる。module から `../../../` で repo 直下を指さないこと。

### Windows に固定した版を確かめる

Windows に固定した版を確かめる script は WSL・Linux の側に残る（Windows には触らない）。

```sh
./nix/scripts/check-winget-version.sh openssh       # winget で固定した版が winget の最新か（名前は openssh・google-japanese-input・ntn・tailscale・ghq・fzf・starship・mise と bootstrap の git・gh・pwsh・vs-buildtools・rustup。gh のログインが要る）
./nix/scripts/check-claude-code-version.sh          # Claude Code の固定した版 (nix/pkgs/claude-code/releases.json) の asset の digest と署名つきの SHASUMS256.txt、7 日たった新しい版（gh のログインと gpg・gpgv が要る）
./nix/scripts/check-codex-version.sh                # Codex CLI の固定した版 (nix/pkgs/codex/releases.json) の asset の digest と codex-package_SHA256SUMS、7 日たった新しい版（gh のログインが要る）
./nix/scripts/check-herdr-app-version.sh            # herdr-app と herdr-core の固定した版の成果物 (core は Windows と Linux) が変わっていないかと、7 日たった新しい版（gh のログインが要る）
./nix/scripts/check-gcloud-version.sh               # Google Cloud CLI の固定した版 (win/pins.json) が GCS にあるかと、7 日たった新しい版
./nix/scripts/check-herdr-app-installers.sh         # herdr-app の公式の install.ps1 が、写したときから変わっていないか（herdr-app を上げるときに流す）
./nix/scripts/windows-pin-updates.sh --candidates   # Windows に固定した版より新しい版と、猶予ごとの上げ先の候補（--json・--list --json は依存の更新の skill が読む口。gh のログインが要る）
```

新しい版の知らせは Windows の runner の手順 `pin-updates` が出す（[`win/README.md`](../win/README.md#固定した版より新しい版の知らせ)）。
`check-*-version.sh` に `--pinned-only` を付けると、固定した版が公式と合うかだけを確かめる（新しい版は見ない）。CI は、固定した版を変える PR で
これを流す（[後述](#ci)）。

経緯は [ADR 010](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/010_win_files_from_wsl_20260928T003933JST/README.md)（WSL から配っていたとき）。

## git について

`programs.git` で `~/.config/git/config` を **生成** している（素のファイル配置ではない）。
目的は 1Password `op-ssh-sign` のパスで、従来は WSL 用と Windows 用がコメントアウトで
並んでおり手で切り替える運用だった。これを登録簿の指定による分岐に置き換えている。

どの OS でも同じにする値（名前とメール・pollenjp-sub の名前とメール・alias・core など・ignore）は、`git.nix` の隣の
`nix/home/modules/git.toml` に書く。Windows の runner の手順 `git-config` も同じファイルを読み、Windows の `~/.config/git/config` に
書く（署名と delta は入れない。[`win/README.md`「git の設定」](../win/README.md#git-の設定)・dotfiles-private の ADR 066
(`docs/adr/066_win_git_config_*`)）。値を足す・変えるときは `git.toml` を直す（`git.nix` に直に書いた値は Windows に届かず、
Linux の CI の `win/runner/tests/git_parity.rs` が落ちる）。`git.nix` に残すのは OS やホストで切り替えるもの（署名・delta・lfs・
includeIf の条件）だけ。

pollenjp-sub の includeIf の条件（`gitdir:~/workdir/github.com/pollenjp-sub`）は旧い `.gitconfig`（ghq の root が `~/workdir` だったころ）の
写しで、末尾に `/` が無いので、そのディレクトリの下の repo には当たらない（今は何にも当たっていない。Windows の runner は
`~/ghq` の下に末尾の `/` を付けて書く）。

署名まわりは `dotfiles.onePassword.enable` で丸ごと切り替わる
（マシンごとの指定は[マシン登録簿](#マシン登録簿-hostsdefaultnix)を参照）。

| 生成される項目 | 有効 | 無効 |
| --- | --- | --- |
| `commit.gpgSign` / `tag.gpgSign` | `true` | 書き出さない |
| `gpg.format` | `ssh` | 書き出さない |
| `gpg.ssh.defaultKeyCommand` | ssh-agent の鍵から `Signing` を含むものを選ぶ | 書き出さない |
| `gpg.ssh.program` | WSL は Windows 側の `op-ssh-sign-wsl.exe`、それ以外は openssh の `ssh-keygen`（home-manager の既定） | 書き出さない |

`defaultKeyCommand` は 1Password が鍵に付ける名前で引くものなので、1Password の
無いマシンでは当たらない。片方だけ残すと「署名しようとして鍵が見つからず commit が
失敗する」状態になるため、無効のマシンでは署名設定を丸ごと省いている。

> ⚠️ **WSL の `defaultKeyCommand` は `ssh-add` が Windows 側であることに依存している。**
> 鍵を持っているのはホスト側 Windows の 1Password なので、`ssh-add -L` が Linux の
> ssh-agent を引くと鍵が並ばず、署名鍵が見つからないまま `commit.gpgSign = true`
> だけが残る。`op-ssh-sign` のパス指定だけでは足りない。差し替えは
> [ssh ラッパー](#wsl-では-ssh-自体を-windows-側に差し替える)が行う。

**WSL でないマシンでは、`ssh-keygen` が `SSH_AUTH_SOCK` のエージェントで署名する**
（[ADR 022](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/022_one_password_outside_wsl_20261018T105655JST/README.md)）。ssh と同じ経路なので、
手元ではそのマシンの 1Password（`SSH_AUTH_SOCK` を `~/.1password/agent.sock` へ向けるのは system の側。
NixOS の laptop は nixos-config の ADR 009）、ssh 先では転送されてきたエージェントの、同じ "Signing" の鍵で署名する。
ラッパーは置かない。

署名が入るのは `onePassword.enable = true` のマシンだけ（公開の登録簿の型には入らない。dotfiles-private に登録したファイルか、
`~/dotfiles/flake.nix` に足したホストで書く）。dotfiles-private に登録した PC は `--host` を付けない（setup が登録したホストを選び、署名を
入れるかもそのファイルの `onePassword` で決まる。[前述](#dotfiles-private-に登録したホスト)）。登録していない PC の `--host` なしの
`setup` は、ローカル flake がホストを定義していなければ止まる（推測で汎用の `<user>@<system>` を選んで署名が外れることはない。
[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)）。登録した PC で `--host <型>` などを付けると、値は登録したファイルではなくそのホストの定義から来るので、
setup が警告する（[ADR 026](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/026_dotfiles_private_hosts_20261020T215857JST/README.md)。ADR 022 の `--host pollenjp@laptop` の
手順は、登録する前の記録で、そのホストは公開の登録簿から消した）。

`git log --show-signature` は `gpg.ssh.allowedSignersFile` が無いのでエラーになる（WSL も同じ）。
署名されたかは `git cat-file -p HEAD` の `gpgsig` か、push したあとの GitHub の Verified で見る。

> ⚠️ **`~/.gitconfig` の symlink は必ず外すこと。**
> git は `~/.config/git/config` を読んだ **後に** `~/.gitconfig` を読むため、
> `main.bash` が張った symlink が残っていると home-manager の設定を黙って上書きする。
> `preflight-unlink.sh` が対象に含めている。

**`git config --global` は使えなくなる。** 書込先の `~/.config/git/config` が store 上の
read-only ファイルになるため。マシン固有の設定を足したい場合は `~/.gitconfig` を作れば
よい（git の読み込み順により home-manager の設定を上書きできる）。

なお **Claude のセッションからの commit だけは署名しない**。1Password の承認ダイアログで
止まるため。また既定では、Claude のセッションの GitHub への push / fetch は ssh ではなく
gh の資格情報（HTTPS）で通す。[Claude のセッションだけ git の設定を変える](#claude-のセッションだけ-git-の設定を変える)を参照。
自分のターミナルでも、fetch 系の abbr / alias（`gf`・`gfp`・`gpul` など）は同じ option で gh を通る
（[fetch 系を gh の資格情報で通す](#fetch-系を-gh-の資格情報で通す-git-gh)）。

### PR の差分からファイルを選んで見る (pjp-pr-diff)

`pjp-pr-diff`（fish の abbr と bash の alias は `gdp`）は、PR 全体の変更ファイルを fzf で選び、
選んだファイルだけの `git diff` を出す（実体は `nix/pkgs/pjp-pr-diff/`。全ホストの PATH に入る）。
Claude に PR を作らせた後、確かめるファイルを絞って読むためのもの。PR の branch の checkout
（`~/.herdr/worktrees/` の子の worktree など）の中で打つ。選んでいる間は、カーソルの行のファイルの差分をプレビューに
出す（端末の 60% の幅で 100 桁が取れれば右、取れなければ下）。

| 操作 | すること |
| --- | --- |
| 文字を打つ | パスで絞る（状態の文字 `M` / `A` / `D` / `R` には当たらない） |
| Tab / Shift-Tab | 選んで、下 / 上の行へ動く（複数選べる。もう一度押すと外れる。端では反対の端へ回る） |
| Enter | 選んだファイル（選んでいなければカーソルの行）の差分を `git diff` で出す。pager は git の設定（delta） |
| Esc | 何も出さずにやめる |

一覧は上からパスの順に並ぶ（`--layout=reverse`。fzf.fish の一覧と同じ向き）。

比べる範囲は `merge-base(<base>, HEAD)` から `HEAD` まで（`<base>...HEAD`）。GitHub の PR の
Files changed と同じ三点の比較で、`<base>` 側が後から進めた変更は混ざらない。作業ツリーの
未コミットの変更は含めない。`<base>` は上から順に決める。

1. `--base <ref>`（`--base=<ref>` でもよい）
2. `gh pr view` が返す、この branch の PR の base（`origin/<名前>`）。main 以外へ向けた PR でも、その PR の差分になる
3. `origin/HEAD`（PR が無い・gh が無い・ログインしていない・通信できないとき）

- PR の base が手元に無い（fetch していない）ときは、3 へ落とさずに止まる。別の base と比べると、
  PR に無いファイルまで並ぶため
- 2 の remote はいつも `origin` と読む。fork から upstream へ出した PR では `--base upstream/<名前>` で指定する
- 2 で GitHub にある PR の head が `HEAD` と違う（push していない・pull していない commit がある）
  ときは、比べるのは手元の `HEAD` のまま、そのことを知らせる
- どれに決めたか・merge-base・ファイルの数は、fzf のヘッダ（`--list` では stderr）に出る

```sh
gdp                          # 選んで出す
gdp --base origin/develop    # 比べる相手を指定する (gh を引かない)
gdp --list | sort            # 選ばずに並べる。push 済みなら gh pr diff --name-only | sort と同じ集合になる
```

`gh pr diff --name-only` は ASCII 以外を含むパスを `"nix/\346\227\245..."` のように引用して出す。
`--list` は git の設定どおり（`core.quotepath = false` なので引用しない）に出すので、日本語などを
含むパスだけ書き方が違う。

rename は元と先の両方を `git diff` に渡すので、rename として出る（`--list` では先のパスだけ）。
空白・改行・タブ・glob の文字（`[ab].txt` など）を含むパスも、そのままのファイルを指す。

### fetch 系を gh の資格情報で通す (git gh)

`git gh <コマンド>` は、GitHub との通信だけを gh の資格情報（HTTPS）に向けて git を呼ぶ（実体は
`nix/pkgs/git-gh/`。全ホストの PATH に入る。`git-gh <コマンド>` と直に呼んでも同じ）。Claude のセッションに
渡しているのと同じ組（`nix/lib/git-via-gh.nix`。[Claude のセッションだけ git の設定を変える](#claude-のセッションだけ-git-の設定を変える)）を
`-c` で付けて git を呼ぶだけで、効くのはそのコマンドの間だけ。origin の URL も git の設定ファイルも書き換えない。
GitHub との通信と認証は、WSL でも `ssh.exe` と 1Password の承認ダイアログを通らない（`pull` が merge commit を
作るときの署名は別で、今までどおり 1Password を通る）。

host option **`dotfiles.agents.gitViaGh.enable`**（既定 true。旧 `dotfiles.claude.gitViaGh.enable` も後方互換エイリアスあり）のマシンでは、fish の abbr と bash の alias の
fetch 系がこれを使う。false なら今までどおり `git`（ssh）で打つ。

| 名前 | true（既定） | false |
| --- | --- | --- |
| `gfp` | `git gh fetch --prune && git gh pull`（`gfp-gh` と同じ中身） | `git fetch --prune && git pull`（`gfp-base` と同じ中身） |
| `gfp-gh` | `git gh fetch --prune && git gh pull` | 同じ |
| `gfp-base` | `git fetch --prune && git pull`（今までの `gfp`） | 同じ |
| `gf`・`gpul`・`gpull`・`gcl` | `git gh fetch --prune` などで打つ | `git fetch --prune` などで打つ |
| `gpr` と `git_*` の関数 | `remote show`・`fetch`・`pull` を `git gh` で打つ | `git` で打つ |
| `gp`・`gpf`・`gpup`（push） | `git`（ssh）のまま | 同じ |

関数は `git_get_default_branch`・`git_fetch_branch`・`git_fetch_base`・`git_branch_cleanup`（`_force` も）・
`git_fetch_pull_request`（`gpr`）。

- `gfp` には `gfp-gh` / `gfp-base` の名前ではなく中身を書いている。fish の abbr は展開した結果をもう一度は
  展開しないので、名前に展開すると、その名前のコマンドが無くて落ちるため
- `gfp-base`・`gfp-gh`・`git gh` は option によらず使える。true のマシンで 1 回だけ ssh で通すなら、`gfp-base`
  か、`git` で直に打つ
- gh が無い・github.com にログインしていないと、`git gh` は git を呼ばずに止まり、gh を通さない打ち方
  （`gfp` なら `gfp-base`）を案内する。ログインしていなければ `gh auth login` と、gh が出した理由も出す
  （そのまま git を呼ぶと、資格情報が取れずに Username の入力待ちになるため）
- 読み替わるのは GitHub の ssh の URL（`git@github.com:` と `ssh://git@github.com/`）だけ。GitHub 以外の remote と
  ssh のホスト別名は ssh を通る
- git の設定ファイルに別の credential helper（`store` など）があっても、github.com には gh だけを使う。`git gh` は
  github.com の helper をいったん空にしてから gh を足す（`gh auth setup-git` が書くのと同じ形）。ほかの host の
  helper はそのまま使われる
- 自分のターミナルの素の git は変わらない。git の設定ファイルで全部を読み替える形にしないのは、エディタの git や
  push まで gh に向く（`insteadOf` は push の URL も読み替える）ため。`programs.gh` を使わない理由と同じ
  （`home/modules/packages.nix`）
- abbr / alias は `home-manager switch` だけで変わる（開き直したシェルから）。Claude の側の反映は `setup --update` まで要る

```sh
gfp                       # true のマシンでは git gh fetch --prune && git gh pull に展開される
git gh ls-remote origin   # 1 回だけ gh で通す
gfp-base                  # true のマシンで 1 回だけ ssh で通す
```

#### setup の取得も gh で先に試す

`dotfiles.agents.gitViaGh.enable` のマシンでは、`setup` が GitHub から取るところも `git gh` を先に試す（TKT-221）。
ssh を張り直したあとの長く続く端末の中のように `SSH_AUTH_SOCK` が消えた socket を指していても、gh が使えれば
ssh-agent に触れずに取れる。

| どこ | 取るもの |
| --- | --- |
| `bootstrap-claude-skills.sh` | claude-skills の clone と取得 |
| `bootstrap-dotfiles-private.sh` | dotfiles-private の clone と取得 |
| `setup.sh`（`--self-update`） | 本体の fetch（origin が GitHub の ssh の URL のとき。https の origin は ssh-agent に頼らないので、今までどおり `git` で取る） |

3 つとも同じ関数 `git_github` を持ち（単体で配るので共通のファイルにしない。`git-github-helpers-test` が
本文の一致と振る舞いを見る）、次の順に試す。public な `bootstrap-agent-skills.sh`・`bootstrap-cc-pages.sh` は資格情報なしの HTTPS で取るため `git_github` を使わない。

1. `~/.local/state/dotfiles/git-via-gh.json`（home-manager が option の値を書く。jq を使わずに読む）の
   `enable` が `true` でなければ、今までどおり `git`（ssh）だけで取る
2. gh か git-gh が無い・`gh auth token --hostname github.com` が通らないなら、その理由を 1 行出して ssh で取る
3. `git gh` で取る。取れたら「gh の資格情報 (HTTPS) で取りました。」を出す
4. `git gh` で取れなければ ssh で取り直し、取れたら警告する。最後のまとめにも出る（gh の token が切れていると
   Claude の git も通らないため。`gh auth status` で確かめる）

- どちらでも取れなければ、今までどおり手元の clone のまま続ける。警告の続きの行は、試した経路に合わせて
  `ssh -T git@github.com`・`gh auth login`・`gh auth status` を案内する
- gh が使えずに ssh へ回したことは、まとめに出さない（未ログインは `bootstrap-claude-env` が既にまとめに出す）
- bootstrap の 2 つは、取得（`fetch`）と `merge --ff-only` を分けている。ssh で取り直すのは取得の失敗だけで、
  履歴が分岐して fast-forward できないときは、その警告を 1 回だけ出す
- 状態ファイルは switch で置かれるので、option を変えた直後の `setup --update` では switch の後の手順から効く。
  本体の更新は switch より前に走るので、前の世代の値で動く
- `git gh clone` で取っても origin の URL は ssh の形のまま残る。option を false にしても、その clone は ssh で取れる

### ghq の repo をまとめて最新にする (pjp-ghq-pull)

`pjp-ghq-pull` は、ghq の repo を org（`host/owner`）・repo 単位の木で選び、選んだ repo の既定 branch を
`fetch --prune` と fast-forward で最新にする TUI（実体は `nix/pkgs/pjp-ghq-pull/`。Rust。全ホストの PATH に入る）。
Windows でも同じ crate を、CI が配った Release (無ければ cargo) から runner が置く（`win/README.md` の
「[pjp-ghq-pull (ghq の repo をまとめて最新にする)](../win/README.md#pjp-ghq-pull-ghq-の-repo-をまとめて最新にする)」）。
そのまま進められない repo は確認待ちに回し、答えを待つ間もほかの repo は並列（既定 8 本）で進める。端末で起こす
（端末でなければ何もせずに止まる）。

```sh
pjp-ghq-pull                  # 選ぶ画面を開く
pjp-ghq-pull -j 4             # 並列を 4 本にする
pjp-ghq-pull --no-via-gh      # この回だけ fetch を素の git (ssh) で打つ (--via-gh はその逆)
pjp-ghq-pull --timeout 300    # fetch の時間切れを 300 秒にする (既定 120)
pjp-ghq-pull --root /tmp/x    # ghq の root の代わりに /tmp/x の下を出す (GHQ_ROOT=/tmp/x で ghq を呼ぶ)
```

選ぶ画面のキー:

| キー | すること |
| --- | --- |
| Space | カーソルの行を on/off。org の行は、下の repo が全部 on なら全部 off、でなければ全部 on |
| a / n | 全選択 / 全解除（絞り込み中は絞り込んだ repo だけ） |
| ← / → | org を畳む / 開く |
| / | 絞り込む（repo の相対パスに含むか。大文字小文字は区別しない。Enter で確定、Esc で消す） |
| Enter | 選んだ repo で始める |
| q / Esc | 何もせずにやめる |

- org の印は、下の repo が全部 on なら `[x]`、一部なら `[-]`、全部 off なら `[ ]`
- repo の行の右に今の branch を出す。既定 branch でない branch は黄、追跡中のファイルに変更がある repo には赤の
  「変更あり」（手元だけを見る。通信しない）。外したい repo は Enter の前に外す
- 上の行に経路（`git gh (gitViaGh)` か `git`）と選んだ数
- Enter で選んだ組を `$XDG_STATE_HOME/pjp-ghq-pull/deselected`（無ければ `~/.local/state/pjp-ghq-pull/deselected`）に
  残し、次に開いたときの初期値にする（外していた repo の絶対パスを 1 行 1 つ）。新しく `ghq get` した repo は on で出る。
  読めないときは全部 on で始める

1 つの repo の流れ:

1. git の work tree の直下でない entry（bare の repo など。ghq の hg などの repo は初めから出さない）は、何もせずに
   スキップ。作業途中（rebase・merge・cherry-pick・revert の途中か、`index.lock` がある = ほかの git が動いている）・
   origin が無い repo は、fetch せずに確認待ち
2. `fetch --prune origin`（gitViaGh なら `git gh fetch --prune origin`）。確認が要る repo でも先に流す
3. 既定 branch（`origin/HEAD` の指す branch。無ければ `origin/main`、`origin/master` の順。`git remote set-head` は
   打たない）と、その upstream で ahead / behind を数える
   upstream が origin の branch でない（fork で `upstream/main` を追うなど）ときは、fetch していない remote と比べて
   「最新」と言わないよう、確認待ちにする
4. behind = 0 なら「最新」で終える（未 push の commit・変更・別の branch があっても問わない）
5. 既定 branch にいて、追跡中のファイルに変更が無く（未追跡のファイルは数えない）、ahead = 0 なら
   `merge --ff-only` で進める（結果は `git pull --ff-only --prune` と同じで、通信は fetch の 1 回だけ）
6. それ以外は確認待ち

確認待ちの理由と選べること（理由が重なったら上から先のものを問う）:

| 理由 | 選べること |
| --- | --- |
| 作業途中・既定 branch か upstream が無い・upstream が origin でない | s 何もしない |
| fetch の失敗（時間切れ・認証など） | s 何もしない / t もう一度 |
| 既定 branch でない（別の branch・detached） | s / u checkout せずに既定 branch だけ進める / c 既定 branch に切り替えて進める（変更が無いときだけ。detached なら、HEAD の commit がどれかの branch にあるときだけ） |
| 追跡中のファイルに変更がある | s / f そのまま fast-forward を試す（重なるファイルがあれば git が止め、変更は残る） |
| 分岐している（merge commit が要る） | s / m merge commit を作る / r rebase する（途中で止まったら中断して元に戻す） |

実行中の画面:

- 上に「完了 n/m」と「確認待ち k」、中に repo ごとの状態（待ち・fetch 中・更新 +N・最新・確認待ち・スキップ・失敗）、
  下に確認待ちの欄（来た順）
- 答えのキー（s t u c f m r）は、確認待ちの欄にいるときだけ効く（Tab で一覧と行き来する）。d で詳細
  （`git status -sb` と、既定 branch と upstream の log。fetch の失敗は stderr も）
- 答えると、その repo の続きを作業の列に積み、すぐ次の問いへ移る。答えを流す前に判定をやり直し、問いの後に repo が
  変わっていれば（変更を足したなど）流さずに問い直す
- 今の問いの repo は ▶ の行で目立たせる。問いが替わってから 1 秒は、repo の形を変える答え（u・c・f・m・r）を受けず、
  受けなかったと知らせる（答えると次の問い = 別の repo が同じ所に出るので、二度押しや押しっぱなしの 2 打目が別の repo の
  merge などにならないように）。押しっぱなしの間は待ちが延びる。s・t・d はすぐ効く
- m・r が途中で止まったら `--abort` で元に戻す。未解決のファイルがあれば「衝突」、無ければ（commit の署名の失敗・hook
  など）「衝突ではない」として stderr を添え、分けて出す。`--abort` も失敗したら「元に戻せなかった」と repo のパスを
  出す（手で直す）
- q（Ctrl-C も）で終えると、確認待ちとまだ始めていない repo は「何もしない」になる。動いている git は止めずに、
  終わるのを待ってから閉じる（git を途中で止めると `index.lock` や途中の merge が残るため。通信は時間切れで終わる）。
  その repo の次の git（fetch の後の fast-forward など）は起こさず、「やめたので途中で止めた」にする
- 閉じると、更新・最新・スキップ・失敗の一覧を端末（stdout）に残す。失敗には git の stderr の最後の 3 行を添える。
  失敗があれば終了コード 1

gitViaGh（`dotfiles.agents.gitViaGh.enable`。[前述](#fetch-系を-gh-の資格情報で通す-git-gh)）:

- `~/.local/state/dotfiles/git-via-gh.json` の `enable` が `true` なら、fetch を `git gh` で打つ。merge・rebase・
  checkout は通信しないので、経路によらず素の git で打つ
- on なのに `git-gh` か `gh` が無い・gh が github.com にログインしていないときは、画面を開く前に止まって
  `gh auth login` を案内する。ssh へは黙って倒さない（WSL では repo の数だけ 1Password の承認が出かねないため）。
  `--via-gh` / `--no-via-gh` でその回だけ上書きできる

安全のための決まり:

- push・stash（`merge.autoStash` の設定があっても）・reset・branch の削除はしない。選んでいない repo と、既定 branch
  以外の branch（問いで選んだときを除く。`rebase.updateRefs` の設定があっても）は触らない
- git は端末から切り離して（新しい session（Windows は窓の無い別の console）・stdin なし・`GIT_TERMINAL_PROMPT=0`）呼び、
  パスワードの入力待ちを失敗にする。`core.sshCommand` などのユーザーの設定はそのまま効く
- fetch が時間切れになると、git を孫（ssh・git-remote-https など）ごと止める。Linux・macOS は process group に SIGTERM（2 秒で
  終わらなければ SIGKILL）、Windows は git を入れた Job Object ごと止める（穏やかに止める手が無いので、git が lock を消す間は無い）
- 1 つの repo に git を 2 本同時に流さない。merge commit を作るのは m を選んだときだけ（commit の署名の設定があれば
  1Password の承認が出るので、m と r には時間切れを付けない）

対象の外: push・submodule・LFS・ghq の外の repo（`~/.herdr/worktrees/` の子の worktree など）・端末の無い所（cron・Claude の Bash）。
WSL・macOS・Windows のネイティブ（PowerShell。上の win/README.md の節）が対象。

**試すときは `~/ghq` に向けない**（fetch と merge で checkout が変わる）。一時ディレクトリに bare の remote と clone を
作り、`--root` でその ghq root を指す。テストは `nix/pkgs/pjp-ghq-pull/tests/`（何を確かめるかは各ファイルの先頭）に
あり、flake の checks の `pjp-ghq-pull-test`（試験を外した package を `doCheck = true` に戻した build の中の `cargo test`。全 system）と `pjp-ghq-pull-lint`
（`cargo fmt --check`・`cargo clippy --all-targets -- -D warnings`。Linux だけ）が流す。Windows の clippy と test は CI の
`win-runner`（windows-latest。偽のコマンドは Git for Windows の sh で起こす。偽の `git` を置くテストと、PATH に ghq が無いときのテストは Unix だけ）が流す。直すときの道具は
`nix/pkgs/pjp-ghq-pull` の中で `nix develop ../..#pjp-ghq-pull`（cargo・rustc・clippy・rustfmt・git・ghq）。
crate の版は公開から 7 日以上経ったものに限る（cargo には猶予の設定が無いので、`Cargo.lock` を作り直したら
crates.io の公開日時を見て、新しすぎる版は `cargo update -p <名前> --precise <前の版>` で下げる）。`Cargo.lock` の版に届け出の済んだ
脆弱性が無いかは、CI の `cargo-lock-vulns` が PR と毎朝照らす（[前述](#cargolock-の既知の脆弱性-osv-scanner)）。

### GitLab の CLI (glab)

`glab` は GitLab の公式の CLI で、merge request・issue・CI・API を端末から扱う（`gh` の GitLab 版）。
nixpkgs の `pkgs.glab` を `home/modules/packages.nix` で入れる（`dotfiles.glab.enable`。既定は [設定グループ](#設定グループ) の `almost`・`all` で on、`minimum` で off。`minimum` のホストで入れるなら `dotfiles.glab.enable = true;` を足す）。
版は `nix/flake.lock` の nixpkgs の pin で決まる（Windows 側は `win/glab/Install-Glab.ps1` で winget の `GLab.GLab` を固定版で入れる。[`win/README.md`](../win/README.md#gitlab-cli-glab)）。

設定ファイルは置かない。token と設定は glab 自身が `~/.config/glab-cli/config.yml` に書くので、store の読み取り専用のファイルにすると glab が書けなくなる（`programs.gh` を使わないのと同じわけ。home-manager の `programs.glab` も、宣言の設定と glab が書く状態を混ぜられずに外された）。

ログインは自分の端末で、GitLab のホストごとに 1 回打つ。

```sh
glab auth login --hostname <ホスト> --insecure-storage   # Token を選び、Personal Access Token を貼る
glab auth status                                          # 確かめる
```

- token は GitLab の画面で作る Personal Access Token（scope は `api`。personal access token の `api` は、git の HTTPS の読み書きも含む）
- token は `~/.config/glab-cli/config.yml`（mode 0600）に平文で入る。`gh` の token が `~/.config/gh/hosts.yml` に入るのと同じ扱い。
  `--insecure-storage` は OS の keyring を探さずに設定ファイルへ書く（付けないと、keyring のあるマシンでは keyring に入る。WSL には keyring が無く、警告を出して設定ファイルに書く）
- 貼る代わりに `--stdin` で渡すと、問いを出さずにログインする（git の protocol は `--git-protocol https` で渡す）
- 「Choose default Git protocol」で HTTPS を選ぶと、続けて「Authenticate Git with your GitLab credentials?」と聞かれる。**No** で答える。Yes は `git config --global` で credential helper を書こうとして、読み取り専用の `~/.config/git/config`（[前述](#git-について)）で落ちる（token はその前に書かれる）。書けても、helper は glab の store のパス（版を上げると消える）を指す

HTTPS の remote の fetch・push に glab の token を使わせる git の credential helper（`glab auth git-credential`）は、dotfiles に書かない。使う GitLab のホスト名をこの public な repo に書かないため。clone ごとに、その `.git/config` に書く。

```sh
# clone の -c は、新しい .git/config に書いてから取るので、clone の取得にも効く
git clone -c 'credential.https://<ホスト>.helper=!glab auth git-credential' 'https://<ホスト>/<group>/<repo>.git'
# 前に clone した repo には後から書く
git -C <repo> config --local 'credential.https://<ホスト>.helper' '!glab auth git-credential'
```

- `!` を含む値は一重引用符で囲む（bash の対話の shell では、二重引用符の中の `!` が履歴の展開になる）
- helper は `glab` を PATH から引く形で書く（store のパスは版を上げると変わる）
- SSH の remote（GitLab に SSH 鍵を登録して使う）なら helper は要らない
- github.com だけを gh に向ける仕組み（`git gh` と Claude のセッションの設定。[前述](#fetch-系を-gh-の資格情報で通す-git-gh)）は、GitLab の remote を読み替えない

## ssh について

`programs.ssh` で `~/.ssh/config` を**生成**しているが、中身は Include の 1 行だけ。

```
Include config.d/*.ssh_config
```

（`ssh` は相対パスの `Include` を `~/.ssh/` 基準で解決する。前はこのマシンを名乗る `SetEnv PJP_SSH_CLIENT` も書いていた。
受け取る側の ssh 先の agent の固定名の仕組みを旧 herdr とともにやめて外した。[旧 herdr をやめた](#旧-herdr-をやめた)）

接続先の実体は private な [pollenjp/dotfiles-private](https://github.com/pollenjp/dotfiles-private) の
`ssh/*.ssh_config` にある（公開したくないので、この repo にも `/nix/store` にも置かない）。
`bootstrap-dotfiles-private.sh`（order 50）が clone / pull し、`bootstrap-ssh-config.sh`（order 60）が
`~/.ssh/config.d/` へ symlink する。どちらも `setup --update` で毎回走る。

```sh
./nix/scripts/bootstrap-ssh-config.sh
```

冪等。dotfiles-private を取れていない・`ssh/` が空なら、今ある symlink を外さずに警告だけ出す（処理は止めない）。

| `~/.ssh/config.d/` の中身 | 出所 |
| --- | --- |
| `*.ssh_config` (symlink) | dotfiles-private の `ssh/`。スクリプトが張る |
| それ以外 | 手で置いたマシン固有の設定や、ほかのツール（my-cloud など）が書いた設定。スクリプトは触らない |

正本からファイルが消えた場合、それを指す symlink はスクリプトが外す（以前の `.ssh` submodule を指す
symlink も外して張り替える）。手で置いたファイルや、ほかを指す symlink には触らず、同じ名前のものが
あれば上書きせずに警告する。

マシン固有の設定を足すときは `~/.ssh/config.d/` にファイルを置く。
`ssh` は同じキーワードについて**最初に得た値**を採るので、**ファイル名の順序が
優先順位**になる。実効値は `ssh -G <ホスト名>`、読んだファイルは `ssh -v -G <ホスト名>` の
`Reading configuration data` の行で確認できる。

Windows 側（`%USERPROFILE%\.ssh`）へは Windows の runner の手順 `ssh-config` が同じ形で
コピーする（Windows の `config` の `SetEnv PJP_SSH_CLIENT` の行も、Windows の herdr の TUI とともに外した）。
[`win/README.md`「ssh の設定」](../win/README.md#ssh-の設定) を参照。

### ⚠️ 既存の `~/.ssh/config` がある場合

`main.bash` は `~/.ssh/config` に `Include` 行を**追記**していたので、多くのマシンでは
実ファイルとして存在する。home-manager はこれを上書きせず
`Existing file '...' would be clobbered` で中断する。

退避は [`--backup`](#既存ファイルを退避するか選ぶ) が行う（`~/.bashrc` などと同じ扱い）。
`~/.ssh/config` は `hm_managed_paths` に入れてあるので、指定が無ければメニューが訊いてくる。

**退避先の `~/.ssh/config.backup` は Include されないので、設定としては効かなくなる。**
残したい `Host` ブロックは中身を見てから `~/.ssh/config.d/` へ手で移すこと。

> 設計の経緯（中身を Nix で配らない理由、退避を `--backup` に一本化した理由、
> `config.d` へ移す案を棄却した実測）は
> [ADR 003](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/003_nix_ssh_config_20260810T210714JST/README.md) を参照。
> 接続先を `.ssh` submodule から dotfiles-private へ移し、Windows へも配るようにした経緯は
> [ADR 016](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/016_ssh_config_from_dotfiles_private_20261012T131912JST/README.md)。

### WSL では ssh 自体を Windows 側に差し替える

1Password の ssh-agent は**ホスト側 Windows**にいる。この dotfiles は npiperelay や
socat で `SSH_AUTH_SOCK` を橋渡ししていないので、WSL 側の Linux ssh からは agent が
見えない。そこで `ssh` / `ssh-add` そのものを Windows 側の実体へ `exec` する
ラッパーに差し替える。

| 配置先 | 実体 | 何をする |
| --- | --- | --- |
| `~/.local/bin/ssh` | `nix/files/bin/ssh-wsl.sh` | `exec ssh.exe "$@"` |
| `~/.local/bin/ssh`（SSH の中継を使うマシン） | `nix/files/bin/ssh-wsl-op-reason.sh` | `exec op-reason-ssh "$@"`（`op-reason-ssh` が呼び出しの事実を付けて `ssh.exe` を起こす。[後述](#ssh-の中継を使う)） |
| `~/.local/bin/ssh-add` | `nix/files/bin/ssh-add-wsl.sh` | `exec ssh-add.exe "$@"` |

置かれるのは **WSL で `onePassword.enable = true` のマシンだけ**（レガシーの
`main.bash` は `uname` と `ssh.exe` の有無で実行時に判定していたが、Nix 経路では
[登録簿](#マシン登録簿-hostsdefaultnix)の指定で決まる）。`$HOME/.local/bin` は
`home.sessionPath` で PATH の前に入るので、これがディストリの `ssh` より先に当たる。

Linux 側の ssh を使いたいときは `USE_LINUX_SSH=1` を渡す（ラッパー側の分岐）。

```sh
USE_LINUX_SSH=1 ssh <ホスト名>
```

このため、WSL の `ssh` が読む設定は Windows 側の `%USERPROFILE%\.ssh\config` になる（WSL 側の
`~/.ssh/config` が効くのは `USE_LINUX_SSH=1` のときだけ）。Windows 側の設定は
Windows の runner の手順 `ssh-config` が置く（[`win/README.md`「ssh の設定」](../win/README.md#ssh-の設定)）。

**git の署名もこれに依存している。** `gpg.ssh.defaultKeyCommand` は `ssh-add -L` の
出力から `Signing` を含む鍵を選ぶので、`ssh-add` が Linux 側だと 1Password の鍵が
並ばない。詳細は[git について](#git-について)を参照。

> ⚠️ **`main.bash` 経路から移行するマシンでは、同じパスの symlink を先に外すこと。**
> `preflight-unlink.sh` が対象に含めているので、[手順 2](#新規マシンの手順) を
> 飛ばさなければよい。
>
> 外し忘れても複製が verbatim なので通常は通る（下表）。止まるのはどちらかを
> **編集していた場合**で、そのとき `-b` は効かないので手で外すしかない。
>
> | 旧 symlink | switch の挙動 |
> | --- | --- |
> | 生きている / 中身が同じ | 警告のみ（`will be skipped since they are the same`）で store のリンクに置き換わる |
> | 生きている / 中身が違う | `would be clobbered` で中断。**symlink は `-b <拡張子>` の退避対象外**なので手で外す |
> | リンク先が消えている | 警告も出ずに置き換わる |
>
> リンク先が消えている状態そのものは、switch する前が危ない。本体を ghq 配下へ移すと
> `~/dotfiles/bin/ssh-wsl.sh` が無くなるが、**bash は dangling な symlink を読み飛ばして
> PATH 探索を続ける**ので、エラーも警告も出ないままディストリの `ssh` にすり替わる
> （bash 5.2 で実測）。気づく合図が無いので、移行後は `command -v ssh` が
> `~/.local/bin/ssh` を指しているか確認するとよい。

Windows (Git for Windows) 用の `bin/ssh-*-git-for-win.sh` は移さず、旧経路と一緒に削除した
（[ADR 013](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/013_remove_legacy_tree_20261007T015646JST/README.md)）。

### WSL の .exe の起動を常時記録する

上のラッパーで、WSL の `ssh` は Windows の `ssh.exe` として 1Password に届く。そのため
**1Password の承認ダイアログは要求元を「Windows Terminal」としか出さない。** しかも承認は
タブ（`wsl.exe`）単位で効くので、一度承認すると同じタブのどのプロセス（tmux の別ペインや
Claude Code など）もダイアログ無しで鍵を使える。要求元が分かるのは Linux 側で `.exe` の
起動を見たときだけなので、そのための道具を 2 つ置く（経緯は
[ADR 012](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/012_wsl_exe_exec_trace_service_20260930T153253JST/README.md)）。

| 道具 | 置かれるマシン | 使いどころ |
| --- | --- | --- |
| `pjp-who-is-asking` | `wsl.enable` | ダイアログが出たら打つ。直近の要求（下の記録。入っていれば）と、いま動いている要求元を Windows と Linux をまたいだ木で出す |
| `pjp-exe-exec-trace` | `wsl.exeExecTrace.enable` | root の systemd の unit で常時動かす。WSL から起動された `.exe` を祖先付きで journald に残す（黙って通った要求も残る） |

#### 入れる

使うマシンは、dotfiles-private に登録したファイルか `~/dotfiles/flake.nix` に足したホストで `wsl.exeExecTrace.enable = true`
（`mkHome` の引数）を書く。eBPF には root が要るので、
**switch だけでは動かない。** unit を `/etc/systemd/system` へ入れるのは setup の手順
`exe-exec-trace` で、「既存マシン更新」（`--update`）の最後に走り、中で `sudo` を呼ぶ。
**`sudo` を付けて打たないこと**（`HOME` が root のものになり、生成された unit を見失うので、
手順は root では断る）。

```sh
~/dotfiles/setup --update   # unit ファイルを生成し、/etc へ入れて起こす (中で sudo を呼ぶ)
```

パスワード無しで `sudo` できないマシンで、端末の無いところ（Claude の Bash ツールなど）から
打つと、手順は入れずに飛ばし、最後の「残りの手作業」に「unit がまだ入っていない」と出る。
そのときは端末から `~/dotfiles/setup --steps exe-exec-trace` を打つ。

unit は `Type=notify` なので、手順の `restart` はトレーサが BPF を読み込み終えるまで待ち、
読み込みに失敗すれば手順も失敗する。起動に失敗し続けたら（WSL のカーネルが更新されて
BPF が読み込めなくなったときなど）10 分に 5 回で諦めて `failed` になる。手順は止まっている
unit を起こし直すので、直るまでは `--update` の最後のこの手順が失敗する
（理由は `sudo journalctl -u dotfiles-exe-exec-trace -n 30` で見る。止めておきたいなら
option を false にする）。

unit の `ExecStart` は store の固定パスにしてある（root がユーザーの書き換えられるパスを
実行しないため）。その代わり、トレーサが更新されたら unit を入れ替える必要がある。
`--update` が switch の後にこの手順も走らせるので、更新と一緒に入れ替わる。手順を外して
走らせたときや `sudo` を訊けずに飛ばしたときは古い版が動き続け、最後の「残りの手作業」に
「入っている unit が古い」と出る。
手順は unit の store パスへ GC root（`/nix/var/nix/gcroots/dotfiles-exe-exec-trace`）を
張るので、`nix-collect-garbage` で動いているトレーサが消えることはない。

#### 読む

```sh
journalctl -u dotfiles-exe-exec-trace -o cat | pjp-exe-exec-trace --pretty           # 全部
journalctl -u dotfiles-exe-exec-trace -o cat --since today | pjp-exe-exec-trace --pretty
journalctl -u dotfiles-exe-exec-trace -o cat -f | pjp-exe-exec-trace --pretty        # 流れてくるのを見る
```

ADR 012 の検証で、agent を使わない `ssh.exe` を git から起動したときの記録（cwd・env・
祖先の cmdline の行は略）:

```
2026-10-01T00:53:26.981+09:00  ssh.exe  pid=446394 uid=1000 distro=this
    argv[0]: ssh.exe
    argv[1]: -o
    argv[2]: IdentityAgent=none
    argv[3]: -o
    argv[4]: BatchMode=yes
    argv[5]: -o
    argv[6]: ConnectTimeout=3
    argv[7]: -o
    argv[8]: SendEnv=GIT_PROTOCOL
    argv[9]: fake@192.0.2.1
    argv[10]: git-upload-pack '/pollenjp/example.git'
    at exec: git(446393) <- zsh(446388) <- claude(15259) <- fish(1328) <- herdr(972) <- …
```

- 引数は 1 引数 1 行で、祖先のコマンドラインは 1 プロセス 1 行で、記録してある分（1 つ 1 KiB
  まで）を切らずに出す。Claude の Bash ツールは `zsh -c 'source <スナップショット> … && eval '<実際の
  コマンド>''` の形で、実際のコマンドが長い前置きの後ろにあるので、祖先の行は長くなる
- 祖先のコマンドラインは、1 つの引数に空白があっても区切りが分かるようシェルの引用でつないで
  記録する（`zsh -c 'echo a b'`）。2026-10-02 より前の記録は空白でつないだまま

- `adm` か `systemd-journal` のグループに入っていれば `sudo` は要らない
- agent に届く `.exe`（`ssh.exe`・`ssh-add.exe`・`scp.exe`・`sftp.exe`・`op-ssh-sign*.exe`）
  以外には「踏み台かもしれない .exe」と付く。`wsl.exe` や `cmd.exe` を経由した要求は、
  `ssh.exe` の祖先が新しいセッションの `/init` で途切れるので、直前に起動した踏み台の祖先を見る
- agent に届くものだけ見るなら `pjp-exe-exec-trace --pretty --only-agent`
- 1 行 1 イベントの JSON。`-o cat` には systemd の「Started …」のような JSON でない行も
  混ざるので、`jq` で読むなら `jq -cR 'fromjson? | select(.agent)'` のように読めない行を飛ばす
- 表示では、記録の中の改行や ESC などの制御文字を `\xNN` にする（記録される側が argv で
  偽の行を差し込んだり端末を操作したりできないように）

ダイアログが出たら `pjp-who-is-asking` を打つ。先に直近 3 分の記録（agent に届く `.exe` と、
`cmd.exe /c ssh.exe …` のようにそれを引数で呼ぶ踏み台）を要求元までの木で出し、そのあとに、
いま動いている要求元を Windows と Linux をまたいだ木で出す。
要求元はダイアログに気付く前に終わっていることが多いので（Claude Code の GitHub SSH の確かめは
3 秒で kill されるが、ダイアログは約 60 秒残る）、たいていは記録の節に答えがある
（[ADR 020](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/020_who_is_asking_recent_journal_20261017T110906JST/README.md)）。

```sh
pjp-who-is-asking                # 直近 3 分の記録と、いま動いている木 (Windows 側は powershell.exe で 1〜2 秒)
pjp-who-is-asking --recent 600   # 直近 10 分まで遡る
pjp-who-is-asking --recent 0     # 記録を読まない
pjp-who-is-asking --no-windows   # Windows 側を省く (記録の節は出す)
```

- 記録の節は古い順で、ダイアログの要求はたいてい一番下（一番新しいもの）。要求元がまだ動いていれば
  「動いている (下の木にも出る)」、終わっていれば「終了済み」と付く
- 記録は「起動された」ことしか分からない。承認済みのセッションから黙って通った要求も並ぶので、
  どれがいまのダイアログの要求かは時刻から推す
- `exeExecTrace.enable` が無いマシンでは、記録の節は「入っていない」の 1 行だけになり、
  いま動いている木は今までどおり出る

#### 外す

`exeExecTrace.enable` を false にして `--update` を打つ。switch の後に走る手順が、
生成された unit が無いので、入っている unit を止めて消す（GC root も消す）。

```sh
~/dotfiles/setup --update
```

#### 気を付けること

- **閉包が約 1.5 GiB 増える。** bcc は実行時に BPF のプログラムを clang でコンパイルするので、
  clang と LLVM を丸ごと持つ
- 常駐中のメモリは約 160 MB。起動のたびに数秒 CPU を使う（BPF のコンパイル）
- 他ディストロの起動も記録されるが、祖先は comm と PID だけになる（その `/proc` は見えない）
- 親が先に終了した要求（`cmd & exit` や `nohup`）は、祖先がセッションの `/init` で途切れる。
  代わりに env（`CLAUDE_CODE_SESSION_ID` / `HERDR_PANE_ID` / `WT_SESSION`）と cwd が残る
- **隠れようとする相手の記録には使えない。** 記録するのは名前が `.exe` で終わる実行ファイルの
  起動だけで、`.exe` でない名前にした Windows の実行ファイル・`$WSL_INTEROP` のソケットを直接
  叩く interop・journald の流量制限を超える大量の起動では抜けられる。パスワード無しで
  `sudo` できるマシンなら、同じユーザーのプロセスは unit ごと止められる。記録できるのは
  「隠れる気の無い呼び出し元」（普通のツールやエージェント）までと考える
- 記録には argv と祖先のコマンドライン（それぞれ 1 KiB まで）が残る。`/var/log/journal` は
  `adm` のグループで読め、`wsl --export` にも入るので、コマンドラインに秘密を渡す使い方には
  向かない

## WSL の eth0 の MTU を上限まで下げ続ける

VPN のトンネルの実効 MTU が WSL の eth0 の MTU より小さく、トンネルの奥から返る ICMP（Fragmentation Needed）が
WSL（NAT モード）まで届かないと、実効 MTU を超える大きさのパケットが黙って捨てられ続ける（PMTU ブラックホール）。
ping や小さい GET は通るので、**つながっているのに大きな送信だけが止まる**（本文が数十 KB ある Claude Code の API の
リクエストは、応答しないまま時間切れになる）。WSL はホスト側のネットワークが変わるたびに（VPN の接続・切断など）
eth0 の MTU を設定し直すので、`/etc/wsl.conf` の `[boot]` の `command` のように起動時に 1 回下げるだけでは足りない
（[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-11-05-wsl-mtu-guard-design.md)）。

`wsl.mtuGuard.enable` のマシンには、eth0 の MTU を上限（`wsl.mtuGuard.maxMtu`。既定 1350）まで下げ続ける見張り
（`nix/pkgs/pjp-wsl-mtu-guard/`）を root の systemd の unit `dotfiles-wsl-mtu-guard` で置く。

- 起動したときに 1 回と、`ip monitor link` のイベントのたびに、eth0 の MTU が上限を超えていたら上限まで下げる
  （イベントが来なくても 30 秒ごとに見直す）。**上げはしない。** VPN を使っていないときも上限のまま（パケットが少し
  小さくなるだけ）
- 下げたときだけ、journal に `eth0 mtu 1392 -> 1350` の形で残す
- 既定の 1350 は、実効 MTU が 1382 のトンネルで測った上限に 32 バイトの余裕を持たせた値。トンネルの実効 MTU が
  もっと小さい回線では下げる（下限は IPv6 の最小の MTU の 1280）

### 入れる

使うマシンは、dotfiles-private に登録したファイルか `~/dotfiles/flake.nix` に足したホストで `wsl.mtuGuard.enable = true`
（`mkHome` の引数の `wsl` の中）を書く。MTU を変えるには root が要るので、**switch だけでは動かない。** unit を
`/etc/systemd/system` へ入れるのは setup の手順 `wsl-mtu-guard` で、「既存マシン更新」（`--update`）で走り、中で `sudo` を
呼ぶ（入れ方は [WSL の .exe の起動を常時記録する](#wsl-の-exe-の起動を常時記録する) の `exe-exec-trace` と同じ。
**`sudo` を付けて打たないこと**）。

```sh
~/dotfiles/setup --update   # unit ファイルを生成し、/etc へ入れて起こす (中で sudo を呼ぶ)
systemctl status dotfiles-wsl-mtu-guard
```

- パスワード無しで `sudo` できないマシンで、端末の無いところ（Claude の Bash ツールなど）から打つと、手順は入れずに
  飛ばし、最後の「残りの手作業」に「unit がまだ入っていない」と出る。そのときは端末から
  `~/dotfiles/setup --steps wsl-mtu-guard` を打つ
- unit の `ExecStart` は store の固定パス（root がユーザーの書き換えられるパスを実行しないため）。手順は unit の store
  パスへ GC root（`/nix/var/nix/gcroots/dotfiles-wsl-mtu-guard`）を張るので、`nix-collect-garbage` で動いている見張りが
  消えることはない
- 見張りの `ip monitor` が落ちたら、systemd が 5 秒おいて起こし直す（諦めない）

### 上限を変える

`wsl.mtuGuard.maxMtu = 1300;` のように書いて `--update` を打つ。unit の中身が変わるので、手順が入れ替えて起こし直し、
eth0 はすぐ新しい上限まで下がる。**上限を上げたときは、見張りは上げないので手で上げる。**

```sh
sudo ip link set dev eth0 mtu <新しい上限>
```

### 読む

```sh
journalctl -u dotfiles-wsl-mtu-guard              # 下げた記録 (eth0 mtu 1392 -> 1350)
ip link show eth0                                  # 今の MTU
```

### 外す

`wsl.mtuGuard.enable` を false にして `--update` を打つ。手順が、生成された unit が無いので、入っている unit を止めて
消す（GC root も消す）。eth0 の MTU はそのまま残る（戻すなら `sudo ip link set dev eth0 mtu <値>`。次に WSL の
ネットワークが変わったときも、WSL が設定し直す）。

### 気を付けること

- **VPN をつないでいる間に見張りが止まっていると、WSL の中の Claude Code 自身が応答しなくなる。** MTU を手で上げて
  試すのは、見張りが動いているときだけにする。固まったら、Windows の PowerShell から
  `wsl -d <ディストロ> -u root -- ip link set dev eth0 mtu 1350` で戻せる
- 前に手で入れた見張り（別の名前の unit）や `/etc/wsl.conf` の boot command は、setup は触らない。dotfiles の見張りが
  enabled・active になってから手で消す（2 つが同時に動いても、どちらも下げるだけなので害は無い）
- WSL を mirrored モード（`networkingMode=mirrored`）にするのも一つの手だが、Docker と `localhost` の挙動が変わるので
  ここでは使っていない

## WSL の xdg-open

`wsl.enable` のマシンの PATH に、URL とファイルを Windows の既定のアプリで開く `xdg-open`（`nix/pkgs/pjp-wsl-xdg-open/`）を
置く（[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-11-07-wsl-xdg-open-design.md)）。
root は要らないので option は無く、WSL でないマシンには入らない。

Linux の CLI（`gh browse` など）は、URL やファイルを開くときに `xdg-open` を呼ぶ（WSL かどうかを見ない）。WSL の Ubuntu には
`xdg-open` が入っていないので、そのままでは開けない。PATH に入るので、`xdg-open` を呼ぶ CLI はどれもこれを使う。

| 渡すもの | すること | 終了コード |
| --- | --- | --- |
| `http://`・`https://` の URL | 既定のブラウザで開く。空白・`"`・制御文字・ASCII の外の文字は `%XX` にする | 0 |
| あるファイル・ディレクトリ | `wslpath -w` で変換して、既定のアプリで開く | 0 |
| `file:///…`・`file://localhost/…` | `%XX` を戻して、上のファイルと同じに開く（`#`・`?` の後ろは外す） | 0 |
| 無いファイル | 開かない | 2 |
| Windows が実行するファイル（`.exe`・`.bat`・`.js`・`.ps1`・`.py`・`.lnk` など。網羅ではない） | 開かない。実行したいなら直に打つ | 4 |
| 末尾が `.` か空白の名前・途中のディレクトリの末尾が `.` のパス | 開かない（Windows では別のファイルを指す） | 4 |
| ほかの scheme（`mailto:`・`ms-msdt:` など）・ほかのホストの `file://` | 開かない | 4 |

終了コードの意味は xdg-utils の `xdg-open` と同じ（ほかに 1 は引数の誤り、3 は `rundll32.exe` が無いとき）。

Windows へは `rundll32.exe url.dll,FileProtocolHandler` で渡す。シェルを通らないので、URL の `&` で切れず、`%` も展開されない。
渡した先の ShellExecute は `xdg-open` より広く、実行ファイルをそのまま起動し、`ms-msdt:` のような scheme を別のアプリへ渡す。
サーバーから受け取った URL を開く CLI からも呼ばれるので、上の表の「開かない」ものは渡さない。

### 反映

`~/dotfiles/setup --self-update --update` で入る（本体の checkout を最新にしてから switch する。[前述](#本体を最新にする---self-update)）。
`~/.nix-profile/bin` はもう PATH にあるので、switch の直後から今のシェルと、そこから起こす CLI でも使える（起こし直さなくてよい）。

### 確かめる

```sh
command -v xdg-open                 # ~/.nix-profile/bin/xdg-open
xdg-open 'https://example.com/?a=1&b=2'   # 既定のブラウザのタブが開く (アドレス欄の & の後ろが残る)
```

### 気を付けること

- 開けたかどうかは `rundll32.exe` の終了コードでは分からない。0 で終わっても開いたとは限らない
- interop が外れていると（`Exec format error`）`rundll32.exe` を起こせず、4 で終わる
- 呼ぶ側の CLI が `xdg-open` の出力と終了コードを捨てると、開かないわけが見えない。そのときは、シェルで `xdg-open <URL>` を打つと
  理由が出る
- `url.dll` の入口には ANSI 版しかないので、ファイルの名前に Windows の ANSI のコードページに無い文字があると開けない
  （コードページが 65001 の PC では当たらない）。URL は `%XX` にしてから渡すので当たらない
- apt の `xdg-utils` を入れても、`~/.nix-profile/bin` が `/usr/bin` より先なのでこちらが当たる。Linux のアプリで開きたいなら
  `/usr/bin/xdg-open` を直に打つ

## WSL の op を理由つきで呼ぶ (1Password CLI)

WSL で 1Password を使うマシン（`wsl.enable` と `onePassword.enable` が両方 true。[ssh の wrapper](#wsl-では-ssh-自体を-windows-側に差し替える)
と同じ）の PATH に、呼ぶ理由を必須にした `op` と、その記録を見る `op-reason-log` と、SSH の中継の入口 `op-reason-ssh`
（[後述](#dotfiles-が入れるもの)）を置く。中身は自作の OSS の [op-reason](https://github.com/pollenjp/op-reason)
（`nix/pkgs/op-reason/`。GitHub の Release の静的な実行ファイルを版と SHA-256 で固定したもの）で、Windows の側（既定は v0.11.0 以降の Per-User MSI インストーラー `op-reason-windows.msi`、Smart App Control 向けの `op-reason-windows.zip` フォールバックあり）も同じ版を Windows の runner の `dotfiles apply` が入れる（[`win/README.md`「op-reason」](../win/README.md#op-reason)）。op の option は無い（SSH の中継は[後述](#ssh-の中継を使う)の `dotfiles.opReason.sshRelay`。[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-11-07-op-wrapper-reason-design.md)・[ADR 044](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/044_op_reason_wrapper_20261108T010145JST/README.md)。
dotfiles の中の wrapper（pjp-op）から op-reason へ移したときに決めたことは、dotfiles-private の
`docs/superpowers/specs/2026-11-15-op-reason-switch-design.md`）。

```sh
op --reason "<なぜ op を呼ぶか>" <op の引数…>
op --reason "infra-v2 の VM を作るのに Proxmox の API の token を読む" read "op://Private/proxmox/token"
op-reason-log                # 直近 1 時間の呼び出し (--since 1d・--all・--json)
op-reason --skill            # AI エージェント向けの手引き (理由の書き方・拒否と時間切れのあとにすること)
```

WSL から `op.exe` を直に打つと、1Password の承認は `op.exe` の直の親に付く。WSL のどの pane から打っても親は同じ `wslhost`
なので、1 回の許可が後の呼び出しにも、ほかの pane（Claude の作業も）にも効き、承認の画面が出なくなる。承認の画面はどの呼び出しでも
「wslhost」としか出ず、誰が何のために呼んだかも分からない。`op` はこれを次のように閉じる（細部は op-reason の README と
`docs/architecture/README.md`）。

| すること | 中身 |
| --- | --- |
| 理由を必須にする | `--reason "<理由>"`（`--reason=<理由>` も。`--` より前ならどこに置いてもよい）。人が打つときも要り、無ければ 2 で断る。理由なしで通すのは `--version` と help（`--help`・`-h`・`help`）だけ。引数なしの `op` は wrapper の使い方を出す |
| 呼び出しごとの Windows のプロセス | 呼び出しのたびに Windows で新しい `op-reason.exe`（動かないときは `launcher.ps1` を新しい `powershell.exe` で）を起こし、その子として `op.exe` を起こす。承認はこのプロセスに付き、`op` が終わると `op.exe whoami` で確かめて `op.exe signout --all` で閉じる |
| 窓 | 承認の画面と同時に、使っている画面（前面の窓がある画面。0.5.0 から。それより前は主の画面）の右上に「時刻・呼び手（Claude Code か人・herdr の workspace と pane）・場所（repo・branch・cwd）・理由・コマンド・読む参照」の窓を出す（読む参照は[後述](#窓の読む参照)）。決めるのは 1Password の画面だけ |
| 記録 | `~/.local/state/op-reason/log.jsonl` に 1 回 2 行（start・end）。op の出力と token は書かず、`--session`・`--secret-key` と `name=value` の値は伏せる。読む参照は start の `refs` に全部入る（値は入らない）。1 MiB で `log.1.jsonl` へ回す |
| 1 つずつ | WSL と Windows の呼び出しを 1 つずつにし（WSL の flock と Windows の mutex `Local\op-reason`）、窓と承認の画面を 1 対 1 にする。前の呼び出しの承認待ちが 90 秒（`OPREASON_LOCK_WAIT`）で終わらなければ、待っている側は 75 で断る。`op … \| op …` は動く（後ろの op が、待つ前に前の op の出力を読み切る。後ろの op が先に lock を取ったときは、前の op が lock を待たずに打ち、窓が 2 つ出る。そのわけは前の op の窓の注意の行に、`op-reason-log` では結果の `(lock skipped)`（日本語なら `(lock を待たず)`）に出る） |
| 共有の承認の見張り | 始まりと終わりに WSL から直の `op.exe whoami` を打ち、通れば（どの pane からも使える承認が残っている）`op.exe signout --all` で消し、記録と通知（Windows・herdr）で知らせる |
| service account・Connect | 環境に `OP_SERVICE_ACCOUNT_TOKEN`（か `OP_CONNECT_HOST` と `OP_CONNECT_TOKEN` の両方）があれば、デスクトップアプリの承認を使わずに走る（窓も承認の画面も出ない）。token はその 1 回の Windows のプロセスにだけ渡す。理由は必須のまま |

op の stdout（binary も）・stderr・終了コードは変えない。終了コードの 2・75・127 は op-reason が断ったもの（op-reason の README の
「終了コード」）。

### dotfiles が入れるもの

| もの | 中身 |
| --- | --- |
| `op`・`op-reason`・`op-reason-log`・`op-reason-ssh`（PATH） | `nix/pkgs/op-reason/` を `nix/home/modules/op-reason.nix` が包んだもの。1 つの実行ファイルを呼び名で切り替える（`op-reason-log` は記録を見る道具。`op-reason-ssh` は下の行）。包みは `OPREASON_EXE` を既定にする（`--set-default`。環境に値があればそちらが勝つ）: Windows の `op-reason.exe` の WSL のパス。`Install-OpReason.ps1` の既定の置き場所 `%LOCALAPPDATA%\Programs\op-reason` を `wsl.windowsUserName` で組み立てた `/mnt/c/Users/<名前>/AppData/Local/Programs/op-reason/op-reason.exe`。表示の言語は決めない（[後述](#表示の言語)） |
| Windows の `op-reason.exe`・`launcher.ps1`・`powershell-entry\` | `%LOCALAPPDATA%\Programs\op-reason`。Windows の `dotfiles apply` の手順 `op-reason` が `Install-OpReason.ps1` で、WSL と同じ版を Release から落として SHA-256 を確かめて入れ、版や導入方式がずれていれば入れ替え・自動移行する（Windows のホストの値の `[tools]` に `onePassword = true`。[`win/README.md`「op-reason」](../win/README.md#op-reason)）。既定の Per-User MSI は Windows のユーザー `PATH` にも追加する（新しい Windows 端末から `op-reason` を直接呼べる。WSL の `op` は `OPREASON_EXE` で直接指し、`launcher.ps1` はその隣から探すため `wsl --shutdown` 前でも動く） |
| `op-reason-ssh`（0.4.0 から） | Windows の `ssh.exe` を、引数と stdin・stdout・stderr をそのままに、呼び出しの事実（Linux の側の根のプロセス・呼び手・herdr・場所・distro・理由。0.10.0 からは `ssh.exe` の頭の引数 `-o#OPREASON_SSH_CALL=<base64>`（OpenSSH は注釈と読み、中継が外してから窓に出す）で渡し、`ssh.exe` の環境には置かない。0.9.1 までは `OPREASON_SSH_CALL` に入れて `WSLENV` で渡した）を付けて起こす。Windows の SSH の中継（`op-reason.exe --ssh-agent`）が、見えない Linux のプロセスを窓に出すためのもの。SSH の中継を使うマシン（`dotfiles.opReason.sshRelay.enable`。[後述](#ssh-の中継を使う)）では WSL の `ssh` の wrapper がこれを起こし（`git`・`rsync` も PATH の `ssh` なので通る）、ほかのマシンでは名前を PATH に置くだけ。中継へ向けるのは Windows の ssh の設定の `IdentityAgent` で、`op-reason-ssh` 自身は向けない（中継を使わないマシンでは、ふつうの `ssh.exe` と同じに動く）。`ssh.exe` は PATH（Windows の PATH を残した WSL の PATH）か `OPREASON_SSH_EXE` で探し、無ければ 127 で断る |
| fish の補完 | `~/.config/fish/completions/op.fish`・`op-reason.fish`（op-reason が `--completion fish` で出した、op を呼ばない補完）。fish に同梱の op の補完は `op completion fish` を打ち、wrapper が理由なしとして断った文が端末に出るので、それより先に読まれる場所に置く |
| `~/.local/state/dotfiles/op-reason.json` | この `op` があるマシンか・`op-reason.exe` の WSL のパス・SSH の中継を使うか・SSH の理由の hook を登録するか（`{"enable": <bool>, "exe": "<パス>" \| null, "sshRelay": {"enable": <bool>, "mode": "<モード>"}, "hook": {"enable": <bool>, "command": "<op-reason のパス>" \| null}}`。`hook` は中継を使うマシンだけ on で、`command` は profile の bin の `op-reason`。`exe` は上の `OPREASON_EXE` の既定と同じ）。hook（[後述](#opexe-の直打ちを止め承認の拒否のあとは問いを出させるフック)・[ssh-agent-notice](#1password-の-ssh-承認を知らせるフック)）・`pjp-op-env`・`pjp-op-ref`・`bootstrap-{claude-hook,codex-hooks,agy-hooks}.sh` が読む |
| op-reason の SSH の理由の hook（0.10.0 から） | `op-reason --hook claude\|codex\|agy` を、SSH の中継を使うマシンの Claude Code・Codex・agy に登録する（setup の `bootstrap-claude-hook.sh`・`bootstrap-codex-hooks.sh`・`bootstrap-agy-hooks.sh`）。設定の `~/.config/op-reason/hook.json`（`nix/files/op-reason/hook.json`）は、この `op` があるマシンに置く（[後述](#ssh-の呼び出しに理由を付けるフック)） |

WSL の setup は Windows の側を入れない。Windows の runner を流さないマシンで `op` を使うなら、op-reason の README の「Windows で」の手順で
`%LOCALAPPDATA%\Programs\op-reason` に入れる（別の場所に入れたら `OPREASON_EXE` をそこへ向ける）。入っていない間の `op` は 127 で断る
（refused の `no-exe`）。

### SSH の中継を使う

op-reason の SSH の中継（`op-reason.exe --ssh-agent`。1Password の SSH agent の前に立ち、鍵を使う呼び出しごとに「誰が・何のために」を
窓に出して許可させる）を、WSL + 1Password のホストで使う（dotfiles-private の ADR 089）。switch は 2 つで、
同じ PC で両方を on にする。Windows の側（op-reason 自身の task・中継を指す `IdentityAgent` のファイル）と、毎日の見え方・1Password の承認・止まったとき・
やめ方は [`win/README.md`「SSH の中継」](../win/README.md#ssh-の中継)。

| option | 中身 |
| --- | --- |
| `dotfiles.opReason.sshRelay.enable` | WSL の側で中継を使うか（`minimum` では既定で false。`all` では、下の条件がそろう WSL で既定で true）。on にできるのは `wsl.enable`・`onePassword.enable` が true のホストだけ（ほかでは評価で止まる）。ホストは `modules` に書く（`modules = [ { dotfiles.opReason.sshRelay.enable = true; } ];`） |
| `dotfiles.opReason.sshRelay.mode` | `per-call`（既定。許可は op-reason の窓で押す）か `show-only`（決めるのは 1Password の画面で、窓は誰が・何のためにを並べる）。Windows のホストの値の `[opReason] sshRelayMode` と同じ値にする |

on のマシンでは:

- `~/.local/bin/ssh` が `ssh-wsl-op-reason.sh`（`exec op-reason-ssh "$@"`）になる（[前述](#wsl-では-ssh-自体を-windows-側に差し替える)）。`USE_LINUX_SSH=1` の道と
  `ssh-add`（`ssh-add.exe`）は今のまま。git・rsync は PATH の `ssh` を使うので通る。`scp`・`sftp` は `/usr/bin/ssh` を起こすので通らない
- `op-reason.json` の `sshRelay` が on になり、hook（[ssh-agent-notice](#1password-の-ssh-承認を知らせるフック)）が、ssh を打つ前に
  「op-reason の窓が出るかも」と知らせ、理由（`OPREASON_SSH_REASON`）を付けさせる
- `op-reason.json` の `hook` が on になり、setup が op-reason の SSH の理由の hook（`op-reason --hook claude|codex|agy`）を Claude Code・
  Codex・agy に登録する。理由の無いコマンドには tool の説明が理由として付き、ssh が見えるコマンドは理由を付けるまで止まる
  （[後述](#ssh-の呼び出しに理由を付けるフック)）
- Windows の側は、Windows のホストの値の `[tools] opReasonSshRelay = true` で runner が置く。WSL の setup は Windows に触らない。当てる順は Windows の `dotfiles apply` が先で、WSL の `setup --update` が後
- 中継が動いていなければ鍵は使えない（黙って 1Password に直に回らない）。1 回だけ直につなぐ書き方は
  `ssh -o 'IdentityAgent=\\\\.\pipe\openssh-ssh-agent' <接続先>`

### 窓の読む参照

op-reason 0.3.0 からは、窓のコマンドの行の下に、その呼び出しが読む `op://` の参照を「読む参照 (N 件・… から)」（英語では
`References to read (N, from …)`）として並べる（細部は op-reason の README と、op-reason の repo の
`docs/superpowers/specs/2026-11-17-refs-in-window-design.md`）。

- 拾うのは、引数（`--` より前で `op://` で始まるもの）・`op inject` のテンプレート（`-i` のファイルか stdin）・`op run` の
  `--env-file`。同じ参照は 1 回で、8 件まで並べ、9 件目からは「ほか N 件」。全部は記録の start の `refs` に入る
  （`op-reason-log --json`）。`op-reason-log` の表は、ファイルか stdin から拾ったときにコマンドへ件数を足す（`op inject (参照 3 件)`。
  英語では `(3 refs)`）
- vault と項目が ID の参照（`pjp-op-ref` が出す形。[後述](#参照を-id-の形に直す-pjp-op-ref)）は、押すと 1Password のアプリで
  その項目が開く（窓は 1Password の承認の画面から focus を奪わない）。名前の参照はリンクにならない
- リンクにはアカウントの ID が要る。承認が通った呼び出しの終わりに、op-reason が `op whoami` の出力からアカウントの ID と
  サインインのアドレスだけを `%LOCALAPPDATA%\op-reason\account.json` に覚え、その後の窓から付く。最初の窓にはリンクが無く、
  そのわけを 1 行出す。ファイルを消すと、次に承認が通るまでリンクは付かない
- `pjp-op-env` はテンプレートを stdin で渡すので、その参照も並ぶ（`pjp-op-env` は理由に参照を並べない。
  [後述](#シークレットを-env-の参照から渡す-pjp-op-env)）
- 参照を拾うのは WSL の実行ファイル、並べるのは Windows の `op-reason.exe`・`launcher.ps1`。どちらかが 0.2.0 のままだと、WSL からの
  呼び出しの窓に一覧は出ない（取り決めは同じなので、断られはしない）。上げる順は[後述](#op-reason-の新しい版を出したとき)

### 表示の言語

dotfiles は表示の言語を決めない（包みに `OPREASON_LANG` を置かない）。op-reason 0.2.0 からは、`op-reason.exe` の窓の右下の
「English | 日本語」で選ぶ。押すと窓はその場で切り替わり（1Password の承認の画面から focus を奪わない）、Windows の
`%LOCALAPPDATA%\op-reason\settings.json` に覚える。その後の呼び出しは、窓・通知・WSL の端末の文・`op-reason-log` の表がその言語になる
（WSL の実行ファイルは、呼び出しのたびに選んだ言語を `~/.local/state/op-reason/lang.json` に写して使うので、WSL の側の文と表には、
押した呼び出しが終わってから効く）。

- 窓で選んでいなければ `OPREASON_LANG`（`ja` で始まれば日本語、ほかは英語）、それも無ければ英語。`LANG`・`LC_ALL`・`LC_MESSAGES` と
  Windows の表示言語では決めない（0.1.0 では `LANG` などで日本語になった。日本語にするなら窓で「日本語」を 1 回押す）
- 選んだのを取り消すなら `settings.json` を消す（WSL の控えの `lang.json` は次の呼び出しが消す）

### Smart App Control と OPREASON_RUNNER

`op-reason.exe` には署名が無いので、Smart App Control（SAC）がオンの Windows では起こすことを断られることがある（版を上げるたびに
評判は振り出しに戻る）。そのとき WSL からの呼び出しは、ひとりでに `launcher.ps1`（Windows に入っている Windows PowerShell 5.1）へ回り、
stderr に 1 行そう出し、記録の end に `fallback` が残る。窓が出るまでは 1〜1.5 秒ほど遅くなる。止められるマシンで毎回の試しと
その 1 行を無くすなら、そのホストの modules（dotfiles-private の `nix/hosts/<ホスト>.nix`）に次を書く:

```nix
home.sessionVariables.OPREASON_RUNNER = "launcher";   # exe を試さず launcher.ps1 だけで動かす
```

`OPREASON_RUNNER=exe` なら回り道をしない。ほかの環境変数（`OPREASON_LOCK_WAIT` など）は op-reason の README の「環境変数」。

### 守る決まり

- **窓が出ていない 1Password CLI の承認の画面は拒否する。** 窓の無い画面は `op` を通らずに `op.exe` を直に打ったもの（道具の中
  など）で、許可すると WSL のどの pane からも使える承認ができる。窓に「ほかにも op.exe が動いています」（英語では
  `Other op.exe processes are running`）と出たときも、どれの承認か分からなければ拒否する。op どうしのパイプで前の op が lock を
  待たずに打ったとき（その窓の注意の行に出る）は、窓が 2 つ出て承認の画面も 2 つ出うる。画面が窓より多ければ拒否する
- **うっかり許可したら、WSL で `op.exe signout --all` を打つ**（`op` を通さずに直に。WSL 全体の承認が消える）。次に `op` を
  打ったときの見張りも消す
- **`op` を止めた後（Claude の Bash の時間切れ・Ctrl+C）に窓の無い承認の画面が残ったら、拒否する。** 許可してしまったら、
  1Password をロックして消す（承認は終わったプロセスに付いたまま、1Password の 10 分の期限まで残る）

### 反映

WSL の `op` は `~/dotfiles/setup --self-update --update`（switch）で、Windows の MSI は Windows の `dotfiles --self-update apply`（手順 `op-reason`）で入る。
版を上げたときは、Windows の側を先に上げる版がある（0.3.0 と、SSH の中継を使うマシンの 0.10.0 がそれ。0.5.0〜0.9.1 はどちらが先でもよい。[後述](#op-reason-の新しい版を出したとき)）。
Claude の hook の登録も同じコマンドが行う（Claude Code を起こし直すと効く。SSH の理由の hook を Codex に足したときは、Codex の `/hooks` で信頼し直す）。fish の補完は新しく起こした fish から効く。前の wrapper
（pjp-op）の記録 `~/.local/state/pjp-op/` は読まなくなる（要らなければ消してよい）。

### 確かめる

```sh
command -v op op-reason-log op-reason-ssh  # ~/.nix-profile/bin/op・op-reason-log・op-reason-ssh
op-reason --version                        # op-reason 0.10.0 (Windows を起こさない)
op                                         # wrapper の使い方 (Windows を起こさない)
fish -c 'complete -C "op "'                # fish の op の補完の候補。op を呼ばず、断りの文も出ない
op --reason "動くかを確かめる" vault list  # 窓と承認の画面が出る。許可すると vault の一覧が出る
op-reason-log                              # 上の呼び出しが approved (日本語なら「許可」) で残る
op.exe whoami                              # WSL の直の op.exe は account is not signed in のまま (承認が漏れていない)
```

確かめに `op --reason … whoami` は使えない。`whoami` は承認を求めず、呼び出しごとのプロセスには承認が無いので、窓だけが出て
`account is not signed in` で終わる。`op` が 127 で `op-reason.exe was not found`（日本語なら「op-reason.exe が見つかりません」）と
断るなら、Windows の側がまだ入っていない
（Windows の `dotfiles apply` か、PowerShell で `Install-OpReason`）。

### 気を付けること

- 1Password の承認の画面は、出てから約 60 秒で時間切れになる。記録は時間切れ（timed out）、拒否すると拒否（denied）になる（op の `[ERROR]` の文言で
  見分ける）。1Password がロック中なら、同じ画面から Windows Hello で解く
- Claude Code の Bash の時間切れや端末の Ctrl+C で `op` を止めると、窓が消えて 1Password の承認の画面だけが残ることがある（窓の
  無い画面なので拒否する）。止められる機会を減らすため、Claude の hook は op を打つ Bash の timeout を長く（600000）するよう促す。
  止められた呼び出しは `op-reason-log` に中断（interrupted）で残る
- 道具の中で `op.exe` を直に打つものは止めない（Claude の hook はコマンドの文字だけを見る）。上の「窓が出ていない承認は拒否」と
  見張りで守る
- `signout --all` は CLI の session をすべて閉じる。同じときにほかの端末で手で打った `op.exe` の session も閉じる
- 長く動く program を `op run` で起こさない（lock と窓が program の間ずっと残る）。値は `pjp-op-env` で解いて渡す（[次の節](#シークレットを-env-の参照から渡す-pjp-op-env)）

### op-reason の新しい版を出したとき

dotfiles が入れる版は自動では上がらない。op-reason の repo で新しい版の Release を出したら、WSL と Windows の両方を **同じ PR で**
上げる（呼び出しの取り決め（payload の版）が変わった版どうしでは、WSL の `op` が Windows の `op-reason.exe` に断られる。0.1.0 から 0.13.0
まで同じ取り決め（版 1。0.9.1 で payload に欄 `stdin`、0.10.0 で欄 `who` と mode `batch` が増えたが、省ける欄で版は 1 のまま）。0.4.0 で足した
`op-reason-ssh` が中継へ渡す `OPREASON_SSH_CALL` も、0.4.0 から 0.13.0 まで同じ版 1。0.10.0 で渡し方が `ssh.exe` の環境から頭の引数に替わった。0.11.0 は Windows 向け Per-User MSI インストーラーの追加が中心、0.12.0 は通知音・窓の折りたたみと配色設定・テスト窓モード・PE バージョン情報などの追加が中心、0.13.0 は Windows PowerShell 5.1 のパイプで item create・edit のテンプレートの頭に付く BOM を落とす直しと、Windows で op・op.exe の直打ちを hook で止める直し（`hook.json` の `deny-op`）が中心で、payload・SSH 中継プロトコルは 0.10.0 と同じ）。自作のアプリの
Release なので、依存の公開からの猶予（7 日）は置かず、中身を SHA-256 で固定する（type-clipboard と同じ。依存の更新の skill
`pjp-dotfiles-deps` も見ない）。

1. Release の `op-reason-x86_64-linux`・`op-reason-aarch64-linux` を落とし、`sha256sum -c` で隣の `.sha256` と同じかを確かめる
2. `nix/pkgs/op-reason/default.nix` の `version` と、`assets` の 2 つの `sha256` を新しい版にする（`installCheck` が `--version` を
   版と照らす）
3. Windows の側は [`win/README.md`「op-reason の新しい版を出したとき」](../win/README.md#op-reason-の新しい版を出したとき)（`Install-OpReason.ps1` の表と既定の版）
4. `nix build ./nix#checks.x86_64-linux.op-reason-state`・`pjp-op-env-test`・`pjp-op-ref-test`（後ろの 2 つは本物の op-reason の
   実行ファイルを通す）と `Install-OpReason.Tests.ps1` を流して PR を出す
5. merge したら、WSL は `setup --update`（switch）、Windows は `dotfiles --self-update apply`（手順 `op-reason`）で揃える。
   WSL の側で入るものが新しい版の窓に頼るときは、Windows の側を先に揃えてから switch する。0.3.0 がそれで、`pjp-op-env` が
   理由から読む参照を外し、その一覧は 0.3.0 の窓が出す（[前述](#窓の読む参照)。WSL の側だけ先に上がると、窓にも理由にも読む参照が
   出ない）。0.5.0 は WSL の側で入るものが新しい窓に頼らない（足すのは `op-reason-ssh` の名前だけで、中継は使っていない）ので、
   どちらが先でもよい（0.6.0 も同じ。変わったのは Windows の SSH の中継の窓と、その記録だけ。0.7.0 も同じで、足したのは Windows の
   `op-reason.exe --settings` と中継の task。WSL の `op-reason --settings` は `op-reason.exe` に回すだけ。0.8.0 も同じで、変わったのは
   Windows の窓（見た目と、中継の許可の後の案内）と、中継の記録だけ。0.8.1 も同じで、変わったのは Windows の Claude Code の
   PowerShell の道具からの呼び出しで出る中継の窓（箱に ssh のコマンドを出す）だけ。0.9.0 も同じで、変わったのは Windows の中継の窓
   （呼び出しのプロセスを木で出し、Claude Code の PowerShell の道具からの呼び出しでは ssh を 1 つずつ聞く）と、中継の記録（答えの
   `allow-ssh` と欄の `by`）と、`--skill` の案内の文だけ。0.9.1 も同じで、WSL の `op` が呼び出しの payload に欄 `stdin`（`inherit` か
`null`）を書き、Windows の `op-reason.exe --run` と `launcher.ps1` がそれに従って `op.exe` に `NUL` を渡す。欄の無い payload（0.9.0 までの
WSL）は `inherit` と読み、0.9.0 までの Windows の部品は欄を読み飛ばすので、片方だけ上がっても断られず、前の動きのまま。直したこと
（WSL からの `op item edit`・`op item create` が承認の後に `invalid JSON provided` で落ちる）は、両方が 0.9.1 になって効く。0.10.0 は、SSH の
中継を使うマシンでは Windows の側を先に上げる: 0.10.0 の `op-reason-ssh` は呼び出しの事実を `ssh.exe` の頭の引数 `-o#OPREASON_SSH_CALL=…` で
渡し、0.9.1 までの中継は環境からしか読まないので、WSL の側だけ先に上がると、WSL からの ssh は `op-reason-ssh` を通らない WSL の ssh として
聞かれ (理由も呼び手も出ない)、窓の ssh のコマンドに `-o#OPREASON_SSH_CALL=…` が出る。0.10.0 の中継は前の `op-reason-ssh` の環境の
`OPREASON_SSH_CALL` も読むので、Windows の側が先なら崩れない。中継を使わないマシンはどちらが先でもよい (`op` の payload の欄 `who`・
mode `batch` は省ける欄で、前の版の Windows の部品は欄を読み飛ばす。`op-reason --batch`・`--pre-approve` は、両方が 0.10.0 になって
使える)）:

   ```sh
   dotfiles --self-update apply --steps op-reason   # Windows の PowerShell で。Windows の op-reason を上げる
   ~/dotfiles/setup --update                        # WSL で。WSL の op と pjp-op-env (switch)
   ```

   1 行目のあと、Windows の PowerShell の `Install-OpReason -Check` で、固定した版の行が「そのまま」（入っている版が固定した版。
   終了コード 0）と出ることを確かめてから 2 行目を打つ。`op-reason.exe` が動いていて入れ替えられなかったら（op の呼び出しの途中）、
   その呼び出しが終わってから 1 行目を打ち直す。Windows の runner を流さないマシンは、1 行目の代わりに `Install-OpReason` を手で流す
   （[`win/README.md`「op-reason」](../win/README.md#op-reason)）

## ask-reason

AI のコーディング エージェントが人に何かを求めるコマンド（管理者の権限（UAC）・ブラウザのサインインなど）を打つ直前に、理由の窓を出す
自作の OSS [ask-reason](https://github.com/pollenjp/ask-reason) を入れ、Claude Code・Codex・agy に hook（`ask-reason hook claude|codex|agy`）を
登録する。窓には理由（大きな字）・求められるものとその画面の出る所・呼び手（エージェントと会話・hc の端末）・場所（repo・branch・cwd）・
コマンドが出る（細部は ask-reason の README。`ask-reason --skill` は AI エージェント向けの手引き）。守る決まりは 1 つで、
**ask-reason の窓の無い確認の画面（UAC・ブラウザのサインイン）は断る。**

switch は `dotfiles.askReason.enable`（設定グループ all では WSL のマシンで既定で on、minimum では off。WSL でない Linux には入れない。
[後述](#wsl-でない-linux)）。窓は Windows の `ask-reason.exe` が出すので、WSL で使うなら同じ PC の Windows の側も入れる（Windows のホストの値の
`[tools] windowsAskReason = true`。runner が入れて、Windows の Claude Code・Codex・agy にも hook を登録する。
[`win/README.md`「ask-reason」](../win/README.md#ask-reason)）。

### dotfiles が入れるもの (ask-reason)

| もの | 中身 |
| --- | --- |
| `ask-reason`（PATH） | `nix/pkgs/ask-reason/`（GitHub の Release の静的な実行ファイルを版と SHA-256 で固定したもの）を `nix/home/modules/ask-reason.nix` が包んだもの。WSL で Windows のユーザー名（`wsl.windowsUserName`。無ければ `wsl.onePassword.windowsUserName`）があれば、包みは `ASK_REASON_EXE` を既定にする（`--set-default`。環境に値があればそちらが勝つ）: Windows の runner の既定の置き場所の `/mnt/c/Users/<名前>/AppData/Local/Programs/ask-reason/ask-reason.exe`。Windows の `PATH` を WSL が読み直す（`wsl --shutdown`）のを待たない。ask-reason は `ASK_REASON_EXE` の所にファイルが無いと `PATH` を探さないので、別の所に入れたら環境の `ASK_REASON_EXE` で向ける。Windows のユーザー名が無ければ足さない（Windows の `PATH` から探す） |
| `~/.local/share/dotfiles/hooks/ask-reason` | hook の入口（hook の command）。profile の bin の `ask-reason` があればそれに替わり、無ければ hook の入力を読み捨てて何も答えずに 0 で終わる（hook が無いのと同じ）。home-manager の activation が置くふつうのファイル（世代に属さない。中身が違うときだけ、一時の名前に書いてから入れ替える）で、off にしても消さない |
| `~/.local/state/dotfiles/ask-reason.json` | hook を登録するか（`{"enable": <bool>, "hook": {"enable": <bool>, "command": "<hook の入口>"}}`。入れないマシンにも書く。`hook.command` は on/off によらず入口）。setup の `bootstrap-claude-hook.sh`・`bootstrap-codex-hooks.sh`・`bootstrap-agy-hooks.sh` が読んで、hook を足す・外す |
| `~/.config/ask-reason/rules.json` | `nix/files/ask-reason/rules.json`（ask-reason を入れるマシンに置く。ask-reason は読むだけで書かない）。Playwright Extension 接続許可の 2 段階承認（`playwright-cli-attach`、`wait: true`）などの追加の規則。Windows にも同じファイルを `win/manifest.toml`（`base = "nix"`）が `%LOCALAPPDATA%\ask-reason\rules.json` へ配る |
| hook | [下の表](#hook) |

flake の input（`pollenjp/ask-reason` の flake）にしないのは、op-reason と同じく、github の input は commit から 7 日の猶予（[新しすぎる revision を
pin しない](#新しすぎる-revision-を-pin-しない-minimumreleaseage-相当)）がかかり、公開したばかりの版を pin すると CI の `lock-age` が落ちるため
（各マシンで Rust の build をすることにもなる）。自作のアプリの Release なので、公開からの猶予は置かず、中身を SHA-256 で固定する（依存の
更新の skill `pjp-dotfiles-deps` も見ない）。

### WSL でない Linux

WSL でない Linux には窓が無い（ask-reason の README の「Linux without WSL」）。hook は呼び出しを記録するだけで、待つ規則（既定では Windows の
UAC の規則だけ）に当たるコマンドは、答える人がいないので止める。理由の無いコマンドを断るのは同じ。窓が出ないので「窓の無い確認の画面は断る」
という決まりも使えない。そのため dotfiles では入れない（`dotfiles.askReason.enable` を true にしても入れず、hook も登録しない。ホストの要約は
「効かない (WSL でない)」と出す）。使うなら ask-reason の README の手順で手で入れて登録する（dotfiles は、手で登録した hook には触らない）。

### hook

| エージェント | 置くもの |
| --- | --- |
| Claude Code | `~/.claude/settings.json` の `PreToolUse`・`PostToolUse`・`PostToolUseFailure` の matcher `Bash` に、exec form で 1 件ずつ: `{"type": "command", "command": "<入口>", "args": ["hook", "claude"], "timeout": 90, "onFailure": "block"}`（`PreToolUse`）と、`timeout` 30 で `onFailure` を書かないもの（後の 2 つ。0 以外で終わったコマンドの後は `PostToolUseFailure` にだけ来る） |
| Codex CLI | `~/.codex/hooks.json` の `PreToolUse`（timeout 90）と `PostToolUse`（timeout 30）の matcher `Bash` の末尾に `<入口> hook codex`。足したとき（と中身を変えたとき）は Codex の `/hooks` で信頼し直す |
| agy | `~/.gemini/config/hooks.json` のキー `dotfiles-ask-reason` に、matcher `run_command` の `<入口> hook agy`（`PreToolUse` は timeout 90、`PostToolUse` は 30） |

- 前（`PreToolUse`）は、規則に当たるコマンドの前に窓を出し（待つ規則なら「続ける」を待つ。答えが無いか「やめる」ならコマンドを断る）、
  理由が無ければ理由の付け方（`ASK_REASON='…' <コマンド>`）を添えて断る。理由はコマンドの `ASK_REASON`、無ければ Claude Code の tool の説明・
  agy のコマンドの要約（Codex は説明の欄が無いので `ASK_REASON` だけ）。後（`PostToolUse`）は窓を閉じ、記録に終わりを書く。規則に当たらない
  コマンドには何もしない。hook は承認しない・コマンドを書き換えない
- timeout は、窓が答えを待つ 60 秒より長くする（短いと、待っている間に hook が切られる）。Claude Code の `PreToolUse` は `onFailure: "block"` で、
  hook が落ちる・時間切れのときもコマンドを止める（ask-reason の README の「Hooks」）。そのため ask-reason の無いマシンに登録すると、全部の
  Bash が止まる。dotfiles は入れるのと登録するのを同じ switch で揃え、`ask-reason.json` の `hook.command`（入口）が実行できなければ登録せず、前に
  登録したものも外す（setup はそう 1 行出す）
- `<入口>` は `ask-reason.json` の `hook.command`（`~/.local/share/dotfiles/hooks/ask-reason`）。profile の bin の `ask-reason` を直に登録しないのは、
  switch で外す・前の世代に戻す・setup が hook を外す手順の前で落ちる、のどれでも `ask-reason` が消えて hook が残り、全部の Bash が止まるため。
  入口は `ask-reason` が無ければ何も答えずに 0 で終わる（窓が出ないだけで、コマンドは止まらない）。入口のパスと中身は世代や版で変わらないので、
  版を上げても登録は書き換わらない（Codex の信頼も外れない）
- [SSH の呼び出しに理由を付けるフック](#ssh-の呼び出しに理由を付けるフック)（op-reason）と並べて置く。Claude Code は合う hook を並べて流すので、
  並びは効かない（どちらも event の末尾の組）。agy は hook をキーの名前の順に流すので、`dotfiles-ask-reason` は guard と `dotfiles-op-reason`
  より前に流れ、op-reason の hook が頭に理由の `export` を足す前のコマンドを見る（ask-reason は、「続ける」の後に `OPREASON_` の変数だけを頭に
  足して打ち直された同じコマンドに前の窓を引き継がせる。Claude Code の auto のモードは hook が書き換えた呼び出しを動かさず、エージェントが
  打ち直すため。その照合は、書き換える前のコマンドを先に見た前提で組まれている）。agy で後ろの guard が止めたコマンドにも窓は出る
  （後の hook が来ないので、窓はエージェントが終わるか 10 分で閉じる）
- 手で ask-reason の README の形で登録していたら、on のマシンでは、Claude Code の分（command の名前が `ask-reason`・args が `hook claude`）は
  dotfiles の形に置き直す。Codex と agy の README の形（キー `ask-reason`・`ask-reason hook codex` だけの command）には触らないので、二重に動かない
  よう手で外す。off のマシンでは、dotfiles が置いたもの（command が `<入口>` のもの・キー `dotfiles-ask-reason`）だけを外し、手で登録したものは残す

### 表示の言語と規則

- 表示の言語（`ASK_REASON_LANG`）は dotfiles では決めない（包みに置かない。op-reason の[表示の言語](#表示の言語)と同じ）。ask-reason の既定は
  英語で、日本語にするなら環境に `ASK_REASON_LANG=ja`（Windows の窓は Windows の側の環境で決まる）
- 規則のファイル（`~/.config/ask-reason/rules.json`。Windows は `%LOCALAPPDATA%\ask-reason\rules.json`）は `nix/files/ask-reason/rules.json` を
  dotfiles が配る（ask-reason を入れるマシンに置き、ask-reason は読むだけで書かない）。既定の規則に加えて、Playwright Extension 接続許可の
  2 段階承認（`playwright-cli-attach`、`wait: true`）を入れている。既定の規則と書き方は ask-reason の README の「Rules」（`ask-reason rules` で今効いている規則を並べる）
- 記録は `~/.local/state/ask-reason/log.jsonl`（`ask-reason log`・`ask-reason log --since 2h`）

### 反映

WSL の ask-reason と hook は `~/dotfiles/setup --self-update --update`（switch と hook の登録）で入る。Windows の `ask-reason.exe` と Windows の
エージェントの hook は Windows の `dotfiles --self-update apply`（手順 `ask-reason`・`claude-hook`・`codex-hooks`・`agy-hooks`）。当てる順は
Windows が先で、WSL が後（WSL の窓は Windows の `ask-reason.exe` が出す。先に WSL を当てても、窓が出ないだけで、待たない規則のコマンドは通る）。
Claude Code・agy は起こし直すと効く。Codex は `/hooks` で信頼すると動く。

### 確かめる

```sh
command -v ask-reason                                   # ~/.nix-profile/bin/ask-reason
~/.local/share/dotfiles/hooks/ask-reason --version     # ask-reason 0.4.0 (hook の入口が ask-reason に替わる)
ask-reason --version                                    # ask-reason 0.4.0 (Windows を起こさない)
ask-reason rules                                        # 今効いている規則 (gsudo・windows-sudo・gh-auth-login・playwright-cli-attach など)
jq '.hooks.PreToolUse[] | select(.hooks[].args? == ["hook", "claude"])' ~/.claude/settings.json
ask-reason show --reason '窓が出るかを確かめる' --rule gh-auth-login --command 'gh auth login'   # WSL: 右上に窓が出て id を出す
ask-reason close --id <上の id>                         # 窓を閉じる
```

Claude Code に「理由を付けずに `gh auth login --help` を打って」と頼むと、hook が理由の付け方を添えて断る。`ASK_REASON` を付けて打ち直すと
窓が出て（`--help` なのでサインインには進まない）、コマンドが終わると閉じる。`ask-reason log` にその 2 つが残る。

### 気を付けること

- hook の入口（`~/.local/share/dotfiles/hooks/ask-reason`）は消さない。switch を外しても入口は残り、hook が外れるまでの間（setup が hook を外す
  手順の前で落ちた・`home-manager switch` だけを打った・前の世代に戻した）も、入口が何も答えずに 0 で終わるので Bash は止まらない。入口を消すと、
  hook が残っている間は全部の Bash が止まる（そのときは `~/dotfiles/setup --update` を打ち直すと、on なら入口を置き直し、off なら hook を外す）
- 窓の無い確認の画面は断る（ask-reason の README の「What it does not stop」）。script の中で動くものや、走っている会話に人が打ったものは
  hook に見えない
- 窓は WSL の ask-reason が `ask-reason.exe` を起こして出す。Windows の `ask-reason.exe` の版は、WSL の実行ファイルと同じにする（依頼の形の版が
  変わった版どうしでは窓が出ない。0.1.0 から 0.4.0 まで同じ 1）

### ask-reason の新しい版を出したとき

dotfiles が入れる版は自動では上がらない。ask-reason の repo で新しい版の Release を出したら、WSL と Windows の両方を **同じ PR で** 上げる。

1. Release の `ask-reason-x86_64-linux`・`ask-reason-aarch64-linux` を落とし、`sha256sum -c` で隣の `.sha256` と同じかを確かめる
2. `nix/pkgs/ask-reason/default.nix` の `version` と、`assets` の 2 つの `sha256` を新しい版にする（`installCheck` が `--version` を版と照らし、
   hook の答えも見る）
3. Windows の側は [`win/README.md`「ask-reason の新しい版を出したとき」](../win/README.md#ask-reason-の新しい版を出したとき)（`Install-AskReason.ps1` の表と既定の版）
4. `nix build ./nix#checks.x86_64-linux.ask-reason-state` と `Install-AskReason.Tests.ps1` を流して PR を出す
5. merge したら、Windows は `dotfiles --self-update apply`（手順 `ask-reason`）、WSL は `~/dotfiles/setup --self-update --update` で揃える

## シークレットを .env の参照から渡す (pjp-op-env)

1Password を使うマシン（`onePassword.enable`。WSL もそれ以外も）の PATH に、`.env` の `op://` の参照を 1 回の op で解き、値を
環境変数に入れて program を起こす `pjp-op-env`（`nix/pkgs/pjp-op-env/`）を置く（[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-11-10-secrets-op-env-design.md)）。
名前の参照を ID の参照に直す `pjp-op-ref`（`nix/pkgs/pjp-op-ref/`。[後述](#参照を-id-の形に直す-pjp-op-ref)）も並べて置く。
値は 1Password にだけ置き、`.env` には参照だけを書く。Claude にこの扱いを決めるのは skill `pjp-secrets` と、ユーザーの CLAUDE.md の
「シークレット」の節（値を会話に貼らせない・ファイルに平文で書かない・値を表示するコマンドを打たない）。1Password を使わないマシン
（`dotfiles.onePassword.enable` が false）には、どちらも「ファイルに平文で書かない」を努力義務にした短い文を配る（条件ブロック
`<!-- @host: onePassword -->`。`nix/files/claude/skills/README.md` の「3 エージェント向けの条件分岐と対象指定」）。

```sh
pjp-op-env --reason "<なぜ値を読むか>" -- <program> [<引数>…]                    # 今の dir の .env を読む
pjp-op-env --reason "kabu の bot を起こすのに API パスワードを読む" -- ./target/release/kabu-bot
pjp-op-env --reason "<理由>" --env-file .env --env-file .env.local -- <program>   # 後のファイルが勝つ
pjp-op-env --dry-run                                                              # op を呼ばず、名前と種類 (参照か値か) を出す
```

`.env` には値の代わりに参照を書く。参照は 1Password のアプリの欄のメニュー「Copy Secret Reference」で取れる。アプリが出すのは
名前の参照で、名前を変えると切れるので、`pjp-op-ref` で ID の参照に直してから書く（[後述](#参照を-id-の形に直す-pjp-op-ref)）。
どちらの参照も同じく解ける。

```sh
KABU_API_PASSWORD=op://vaultid0000000000000000001/itemid00000000000000000001/fieldid0000000000000000004  # ID の参照 (ID は作り物)
KABU_API_KEY="op://Private/kabu station/api key"   # 名前の参照。名前に空白があれば引用符で囲む
LOG_LEVEL=info                                      # 参照でない値はそのまま渡す
```

| 段 | すること |
| --- | --- |
| 1. `.env` を読む | 1 行ずつ文字列として読む（`source`・`eval` をしない）。読めない行があれば、ファイル名と行番号だけを出して 2 で止める |
| 2. program を引く | 実行ファイルを PATH から引く（`.env` を入れる前に引くので、`.env` の `PATH` で替わらない）。無ければ op を呼ばずに 127 |
| 3. 参照を解く | 値の全体が `op://` で始まるものを集め、`op [--reason "[pjp-op-env: <program> に渡す] <理由>"] inject` を 1 回だけ呼ぶ。参照は stdin のテンプレート（参照ごとに乱数の境界の印の行と `{{ <参照> }}` の行）で渡し、解いた値は stdout のパイプで受けてメモリにだけ置く。`--reason` は WSL の op（op-reason。`~/.local/state/dotfiles/op-reason.json` の `enable` が true）にだけ付ける。読む参照は理由に並べない（WSL の op が stdin のテンプレートから拾って窓に並べる。[前述](#窓の読む参照)） |
| 4. 起こす | op が終わってから（WSL の op の lock と承認の窓を放してから）、op の認証の環境変数を外し、値を環境変数に入れて `exec` で program に置き換わる。program は Linux のプロセスとして、同じ pid・stdin・stdout・stderr で動く |

WSL では `op run --env-file=.env -- <program>` を使わない。op は Windows の `op.exe` なので子のコマンドも Windows のプロセスとして
起きる見込みで、WSL の op（[前述](#wsl-の-op-を理由つきで呼ぶ-1password-cli)）は op が終わるまで lock と承認の窓を持つ。長く動く
program を `op run` で起こすと窓が出たままになり、ほかの pane の op は 90 秒待って 75 で断られる。値ごとの `op read` は承認が
値の数だけ出る。

### `.env` の書き方

| 書き方 | 読み方 |
| --- | --- |
| `KEY=値`・`export KEY=値` | 名前は `[A-Za-z_][A-Za-z0-9_]*`。`=` の前に空白を置かない。行頭の空白はよい |
| 空行・`#` で始まる行 | 飛ばす |
| `KEY=値 # コメント` | 引用符なしの値は、空白に続く `#` から後ろを外し、前後の空白を外す（`a#b` の `#` は値） |
| `KEY='値'` | 中をそのまま（エスケープなし） |
| `KEY="値"` | `\\` と `\"` だけを戻し、ほかはそのまま。`$`・`` ` `` は展開しない |
| `KEY=op://vault/項目/欄` | 値の全体が `op://` で始まれば参照（値の途中の `op://` は解かない）。`{`・`}`・制御文字を含む参照は読めない行 |
| 行末の `\r`・頭の UTF-8 の BOM | 外す（Windows のエディタで書いたファイル） |

- 変数の展開・コマンドの置き換え・複数行の値は無い。ファイルはデータとして読む
- 同じ名前は後の行・後のファイルが勝つ。呼び手の環境に同じ名前があっても `.env` が勝つ
- bash が特別に扱う名前は読めない行にして、op を呼ぶ前に止める。整数の属性の名前（`OPTIND`・`RANDOM`・`SRANDOM`・`HISTCMD`・`LINENO`・
  `SECONDS`）は代入で値が算術式として評価され（`$(…)` まで走る）、`_`・`EPOCHSECONDS` などは値が替わり、配列（`GROUPS`・`FUNCNAME`
  など）と読み取り専用の名前（`EUID`・`PPID`・`UID`・`SHELLOPTS` など）は書いた値のまま渡せない。`BASH` で始まる名前・`IFS`・`TMOUT`・
  `GLOBIGNORE`・`POSIXLY_CORRECT` と、`pjp-op-env` が中で使う `_poe_` で始まる名前も同じ

### なぜ安全か

まとめて解いても、値が通る道は「op（`op.exe`）→ パイプ → `pjp-op-env` のメモリ → program の環境変数」の 1 本だけで、ディスク・
引数・端末・記録には出ない。どれも `nix/tests/pjp-op-env.test.sh` が偽の op・vault（WSL の分は本物の `op.sh` も）で確かめる。

| 値が出うる所 | どう防いだか |
| --- | --- |
| ディスク | 一時ファイルを使わない。テンプレート（参照だけ）は stdin のパイプで渡し、値は stdout のパイプで受ける。WSL の op（op-reason）は stdin と stderr の写しをファイルに作らない（前段が op のときと、`-i` の無い `op inject`（`pjp-op-env` はこれ）のときに stdin を読み切ってメモリに持ち、同じ byte 列を op に渡す。承認の結果を見分けるための stderr の末尾もメモリに持つ） |
| 引数（`/proc/<pid>/cmdline`・`ps`） | 値を引数に載せない。op に渡すのは理由と `inject` だけ。環境変数は bash の組み込みの `export` で入れ、外のコマンドを起こさずに `exec` で program に置き換わる（テストは strace ですべての `execve` の引数を見る） |
| `.env` の評価 | `source`・`eval` をしない。値の `$(…)`・`` ` ``・`;`・引用符・空白は文字のまま渡す。代入で値を評価する bash の特別な名前（`OPTIND` など）は読めない行にする。入れた変数の数をループの後で数え、足りなければ program を起こさない |
| 解けない参照・出力の取り違え | fail closed。op が 0 以外で終われば program を起こさない（参照が 1 つでも解けなければ op は 0 以外）。出力は起動ごとの乱数（128 bit）の境界の印で区切り、印の数・順・前後が合わない・NUL がある（環境変数にできない）なら 70 で止める |
| 端末・記録 | 値を表示しない。誤りの文はファイル名・行番号・名前・件数・終了コードだけ。`pjp-op-env` は記録を書かない。WSL の op の記録（`op-reason-log`）に入るのは理由と `inject` と読む参照（start の `refs`）だけ |
| xtrace | 最初の行で `set +x +a +m`（呼び手の `SHELLOPTS`・`BASH_ENV` が xtrace や job control を付けていても外す。job control が付いていると op の出力を受け損なう） |
| op の認証 | `OP_SERVICE_ACCOUNT_TOKEN`・`OP_CONNECT_HOST`・`OP_CONNECT_TOKEN`・`OP_SESSION_*` は op に渡し、program を起こす前に外す |
| 承認の画面 | op を呼ぶのは何件でも 1 回。WSL の op（op-reason 0.3.0 から）は stdin のテンプレートから参照を拾い、窓のコマンド（`op inject`）の下に「読む参照 (N 件・標準入力 から)」として 8 件まで並べる（9 件目からは「ほか N 件」。全部は記録の start の `refs` に入る。`op-reason-log --json`）。理由の頭には値を渡す program が付く（`[pjp-op-env: <program> に渡す]`） |
| lock と窓 | op の出力を読み切り、op が終わってから program を起こす。program が動いている間、ほかの pane の op は待たされない |

守らないもの（op を素で使うとき・`op run` と同じで、`pjp-op-env` で増えも減りもしない）:

- 環境変数は、同じユーザーのプロセスと root から読める（`/proc/<pid>/environ`）
- 値は program の子にも受け継がれる。起こすのはなるべく実行ファイルそのものにする（`cargo run`・`npm run` は build の script や
  依存のコードにも値を渡すので、build してから `pjp-op-env … -- ./target/release/<名前>` で起こす）
- program が値をどう扱うか（ログに出す・外へ送る）

### 終了コード

| コード | いつ |
| --- | --- |
| program の終了コード | 起こした後（`exec` で置き換わる） |
| 0 | `--dry-run`・`--help` |
| 2 | 引数の誤り（理由が無い・空、program が無い、知らない option）、`.env` が無い・読めない行がある |
| 70 | op は 0 で終わったが、出力の形が合わない（NUL・境界の印のずれ）か、環境変数を入れきれない。program は起こさない |
| 127 | 起こす program か op が見つからない（op は参照があるときだけ見る） |
| 126・127 | 承認の後に `exec` に失敗した（実行の権限が無いなど。bash が出す） |
| op の終了コード | op が 0 以外で終わった（1 = 拒否・時間切れ・解けない参照など、75 = ほかの op の承認待ちが終わらない、130 = 止められた）。program は起こさない |

### 参照を ID の形に直す (pjp-op-ref)

参照は vault・項目・セクション・欄のどれも、名前の代わりに ID で書ける（[参照の書き方](https://www.1password.dev/cli/secret-reference-syntax/)）。
名前は 1Password のアプリで変えられ、変えると名前の参照は切れる。項目の ID が変わるのは、項目を別の vault に移したときだけ。
ID は英小文字と数字なので、名前に空白や記号があっても `.env` で引用符で囲まずに済む。WSL の承認の窓では、vault と項目が ID の
参照は押すと 1Password のアプリでその項目が開く（[前述](#窓の読む参照)。名前の参照は開けない）。`pjp-op-ref` は参照を ID の参照に
直して、渡した順に 1 行ずつ stdout に出す。値は出さない。

```sh
pjp-op-ref --reason "<なぜ読むか>" <参照>…
pjp-op-ref --reason "bot の .env に書く参照を ID の形にする" "op://Dev/Example Service/prod/API_TOKEN" "op://Dev/Example Service/stg/API_TOKEN"
```

出力の例（ID は作り物。最後の 1 行は stderr）:

```text
op://vaultid0000000000000000001/itemid00000000000000000001/sectionid00000000000000001/fieldid0000000000000000001
op://vaultid0000000000000000001/itemid00000000000000000001/sectionid00000000000000002/fieldid0000000000000000002
pjp-op-ref: 参照 2 件を ID の形に直しました (op を 1 回呼びました)。
```

| 段 | すること |
| --- | --- |
| 1. 参照を分ける | `op://<vault>/<項目>/[<セクション>/]<欄>[?<attribute など>]` に分ける。`op://` で始まらない・部分が 3 つか 4 つでない・空の部分・制御文字・`-` で始まる vault か項目（op が option と読む）なら、op を呼ばずに 2 |
| 2. 項目ごとに op を 1 回 | vault と項目の部分の組（大文字小文字は問わない）ごとにまとめ、初めて出た順に `op [--reason "[pjp-op-ref: 参照 <N> 件を ID の形に直す (項目 <k>/<M>)。ID だけを抜き出し、値は捨てる] <理由>"] item get <項目> --vault <vault> --format json` を呼ぶ（`(項目 …)` は項目が 2 つ以上のときだけ）。`--reason` は WSL の op（pjp-op）にだけ付ける。同じ項目の参照は何件でも 1 回 |
| 3. ID を抜き出す | op の出力は jq にだけ流し、vault と項目の ID と、セクションと欄を ID か名前（大文字小文字は問わない）で当てた結果だけを受ける |
| 4. 出す | どの参照も直せたら、渡した順に 1 行ずつ出す。1 つでも直せなければ何も出さずに止まり、残りの項目は読まない |

- もう ID の部分は、その ID のまま。`?attribute=…`（`?attr=…`・`?ssh-format=…`）は後ろにそのまま付ける
- セクションの無い欄は `op://<vault>/<項目>/<欄>`。参照にセクションが無くても、欄にセクションがあればセクションの ID を入れる
- セクションか欄が見つからない・同じ名前で 2 つ以上あるときは、参照と件数を出して 1 で止まる（2 つ以上なら、セクションを足すか
  ID で書く）
- 作りつけのセクションの ID には空白のあるもの（`add more` など）がある。出した参照に空白があれば stderr で知らせるので、`.env` では
  `"…"` で囲む
- 項目が 2 つ以上なら op もその数だけ呼ぶ（WSL では承認の画面もその数だけ出る）。同じ項目でも書き方（名前か ID か）が違えば
  別に読む
- 項目を別の vault に移すと項目の ID が変わるので、移したら直し直す
- `.env` を読んで書き換えはしない。既にある `.env` の名前の参照は、`pjp-op-env --dry-run` で参照を見て、`pjp-op-ref` で直し、行を
  入れ替える（skill `pjp-secrets` の手順）

`op item get --format json` の出力は、隠す欄（CONCEALED）の値も含みうる。`pjp-op-ref` はその出力を op から jq へのパイプだけに通し、
shell の変数・ファイル・端末・引数に入れない。jq が出すのは ID と件数だけで、jq の stderr は捨てる（jq の型の誤りの文は、入力の値を
入れて出すことがある）。誤りの文に書くのは参照（名前）・件数・終了コードだけ。どれも `nix/tests/pjp-op-ref.test.sh` が偽の op と
偽の項目（WSL の分は本物の `op.sh` も）で確かめる。

| コード | いつ |
| --- | --- |
| 0 | 直せた・`--help` |
| 1 | セクションか欄が見つからない・同じ名前で 2 つ以上ある |
| 2 | 引数の誤り（理由が無い・空、参照が無い、知らない option、参照の形） |
| 70 | op は 0 で終わったが、出力の形が合わない（JSON でない・項目が 1 つでない・ID が無い） |
| 127 | op か jq が見つからない |
| op の終了コード | op が 0 以外で終わった（1 = 拒否・時間切れ・項目が無いなど、75 = ほかの op の承認待ちが終わらない）。残りの項目は読まない |

### 反映

`~/dotfiles/setup --self-update --update` で入る（`pjp-op-ref` も）。skill `pjp-secrets` と CLAUDE.md の節も同じコマンドで配られる
（Claude Code を起こし直すと効く）。

op-reason を 0.3.0 に上げた変更から、`pjp-op-env` は理由に読む参照を並べない（0.3.0 の窓が並べる）。Windows の `op-reason.exe` が
0.2.0 のままだと窓にも並ばないので、Windows の側を先に上げてから switch する（[前述](#op-reason-の新しい版を出したとき)の 5.）。

### 確かめる

```sh
command -v pjp-op-env pjp-op-ref                         # ~/.nix-profile/bin/pjp-op-env・pjp-op-ref
pjp-op-env --dry-run                                     # .env の名前と種類。参照でない値は出さず、op を呼ばない
pjp-op-env --reason "参照が解けるかを確かめる" -- true   # 承認の画面が 1 回だけ出て (WSL の窓に読む参照が並ぶ)、全部解ければ 0
op-reason-log                                            # WSL: op inject (参照 N 件) の 1 行。参照の一覧は --json の refs
pjp-op-ref --reason "参照を ID の形にする" "<参照>"      # 承認の画面が項目ごとに 1 回出て、ID の参照を出す
```

### 気を付けること

- program が自分で `.env` を読む作り（dotenvy・python-dotenv など）でも、既にある環境変数を上書きしない既定なら `pjp-op-env` が
  入れた値が勝つ。上書きする設定（`override=True` など）にしていると、参照の文字列に戻る
- 知らない repo の `.env` を `pjp-op-env` で読まない。読む参照は WSL の承認の窓に並ぶので、頼んだ覚えの無い項目があれば拒否する。
  参照でない値も環境変数として program に渡るので、`LD_PRELOAD`・`NODE_OPTIONS` のような名前で program に別のコードを読ませられる
  （env-file を読むほかの道具と同じ）
- 承認を待つ間に Claude の Bash の時間切れで止められないよう、Claude に起こさせるときは timeout を長く（600000）し、常駐する program は
  裏で起こす（skill `pjp-secrets`）
- service account の token（`OP_SERVICE_ACCOUNT_TOKEN`）が環境にあれば、op はそれで解く（WSL の op は承認の画面を出さない）。cron の
  ような人が承認できない処理は、専用の vault だけを読める service account で動かす（skill `pjp-secrets`）

## fish

`.fish/*.fish` (17 ファイル / 610 行) は `nix/home/modules/fish.nix` へ**全面移植**した。
レガシー側の数字プレフィックスによる読み込み順制御はやめ、役割別に整理してある。
順序が本質的に効くもの (PATH の前置、mise activate、starship init) だけを
`interactiveShellInit` の並び順で表現している。

内訳: abbr / function / `interactiveShellInit`。

**fisher は不要になった。** `programs.fish.plugins` が `fishPlugins.autopair` と
`fishPlugins.fzf-fish` を宣言的に入れるため、curl でのインストーラ取得と日次
`fisher update` が消える。`~/.config/fish/fish_plugins` も不要。

平坦化で判明した重複 (レガシーでは読み込み順で後勝ちだった):

| 名前 | 先に定義 | 後に定義 (採用) |
| --- | --- | --- |
| `f` | `201_git` の `git fetch` | `250_alias` の `cd ..` |
| `ls` | `060_mise` の `eza` | `250_alias` の `eza --group-directories-first -F` |

## bash

`.bashrc` / `.bash/*.sh` / `shell/*.sh` を `nix/home/modules/bash.nix` へ全面移植した。
内訳: alias / 関数 / `initExtra`。

`programs.bash` が書き出すのは `~/.bashrc` / `~/.bash_profile` / `~/.profile` の 3 つ。
どれも symlink ではない実ファイルとして先に在るのが普通なので、初回の switch では
[退避するかどうか](#既存ファイルを退避するか選ぶ)を選ぶことになる。
`preflight-unlink.sh` の対象 (symlink) には入らない。

**`main.bash:199-219` の bash-completion 取得が不要になった。**
curl + tar で bash-completion 2.11 を落として `~/.bashrc` にローダ行を追記していたが、
`programs.bash.enableCompletion` が置き換える。

`~/.common_shellrc.sh` の source は維持している（マシンローカルの逃げ道。
[後述](#マシンローカルの環境変数-configpjpenv)）。

### bash で壊れていたものを移植時に修正

| 対象 | 症状 |
| --- | --- |
| `cdrepo` | ガードが fish 構文の `if not command -v ghq` で書かれており、bash では `not` が見つからず終了ステータス 127 = 常に偽。一度も発火しない死んだコードだった |
| ssh-agent | `ssh-add` の存在確認が無く、未インストール環境では起動のたびにエラーが出ていた |

### 挙動が変わる点

- **bash でも starship プロンプトになる。** レガシーでは starship を初期化しているのは
  fish だけで、bash は素のプロンプトだった。両シェルで揃えている。
  戻したい場合は `starship.nix` の `enableBashIntegration` を `false` にする。
- `glfg` などの alias 連鎖（`glfg='glf --graph'`）は完全形に展開した（fish 側と同じ形）。
- `echo-PATH` / `echo-PATH-tr` / `echo-PATH-grep` / `git_get_default_branch` は
  alias から関数に変えた（動作は同じ）。

### 移植しなかったもの

`025_mingw` と `205_go_path` の cygpath 分岐（Windows は対象外）、`.bash/02_asdf.sh`
（asdf は使われていない）、`050_common` の `bindkey -v`（zsh 専用のガード付きで
bash では元々発火していなかった）。

## direnv

ディレクトリに入ると、そこの `.envrc` が書く環境をシェルに読み込み、出ると戻す（`nix/home/modules/direnv.nix` の
`programs.direnv`）。hook は fish の `interactiveShellInit` と bash の `initExtra` の、mise の hook より後ろに入る。
`.envrc` の `use flake` は nix-direnv が受け持つ。

```sh
# 1 つの flake に devShell を並べ、ディレクトリごとに選ぶ例
# (repo の nix/flake.nix が devShells.<system>.ch01 を持つとき。道具の flake は path: で読む)
echo 'use flake path:../../nix#ch01' > chapters/ch01/.envrc
echo 'dotenv_if_exists' >> chapters/ch01/.envrc   # 秘密の値は隣の .env に置いて読む (無ければ何もしない)
cd chapters/ch01   # direnv: error … .envrc is blocked. Run `direnv allow` to approve its content
direnv allow       # 中身を確かめてから許す。.envrc を書き換えると、また止められる
```

- 評価した devShell は `.envrc` のディレクトリの `.direnv/` に cache し、`flake.nix`・`flake.lock`（と `devshell.toml`）が
  変わるまで評価し直さない。flake.nix から読む別のファイルを変えたときは `direnv reload` を打つか、`.envrc` に
  `watch_file <ファイル>` を足す
- devShell と flake の inputs には `.direnv/` から GC root が張られ、週 1 回の GC（[前述](#使わなくなったデータの定期削除)）でも
  消えない。要らなくなったら `.direnv/` を消せば root も外れる
- `use flake` にも `path:` を付け、`flake.nix` と `flake.lock` だけのディレクトリを読む。nix-direnv は devShell を作り直す
  たびに `nix flake archive` を打ち、写した store path に GC root を張るので、素のパス（`use flake`・`use flake .`）では
  lazy-trees（Determinate Nix）でも repo 全体が写って残る（`pjp-dep-tools` skill の `references/gotchas.md` の
  「何が /nix/store へ写るか」）
- 読み込むたびの `direnv: export +AR +AS … ~PATH`（devShell では数十個の変数が 1 行に並ぶ）は出さない（`direnv.toml` の
  `hide_env_diff`）。`direnv: loading …` と、止められたときのエラーは出る。初めての評価・ビルドが 5 秒を超えると
  `… is taking a while to execute. Use CTRL-C to give up.` が出る（`warn_timeout` は既定のまま）
- mise の hook と並べて動く。devShell が mise の global のツールと同じコマンド（`node` など）を持つときは、
  そのディレクトリの中では devShell の方が先に引かれ、出ると mise の方に戻る
- `.envrc` は global gitignore で無視しないので、repo に置いて共有できる（その repo の `.gitignore` に `!.envrc` は要らない）。
  秘密の値は `.envrc` に書かず、global gitignore が無視する `.env` に置いて、`.envrc` から `dotenv_if_exists` で読む
  （`.env` が無ければ何もしない。書き換えると読み直す）。commit しない手元だけの `.envrc` は、その repo の
  `.git/info/exclude` に書く
- `.direnv/` は global gitignore に入る

## 証明書の束を OS の信頼ストアに寄せる

自前の証明書の束を持つツール（nixpkgs の python の certifi・uv・venv の requests・gcloud）にも OS の信頼ストア
（`/etc/ssl/certs/ca-certificates.crt`）を読ませるため、Linux のホストでは `NIX_SSL_CERT_FILE`・`SSL_CERT_FILE`・
`REQUESTS_CA_BUNDLE`・`CLOUDSDK_CORE_CUSTOM_CA_CERTS_FILE` を session の環境変数に入れる
（`nix/home/modules/os-ca-bundle.nix`。どのツールがどれを読むかは、その先頭のコメント。
[ADR 028](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/028_os_ca_bundle_env_20261022T180804JST/README.md)）。OS の束から危ない CA を外せば、
これらのツールも揃って拒否するようになる。

- 入れるのは、Linux で束のファイルがあるときだけ（無いホストで入れると、nix 自身も含めて TLS が通らなくなる）
- すでに束を指している変数があれば、残りをそれに揃える（`SSL_CERT_FILE`、無ければ `NIX_SSL_CERT_FILE` の値。
  どちらも無ければ OS の束）。値がある変数は書き換えない。空の変数は値が無いものとして扱う
- bash は login の shell（`~/.profile`）で、fish はすべての fish（`config.fish`）で入る。login でない bash は、
  開いた親（fish など）から継ぐ
- このマシンだけ別の束に向けたいときは、ホストの module で `home.sessionVariables.SSL_CERT_FILE` を書く
  （dotfiles-private の `nix/hosts/` のファイルか `~/dotfiles/flake.nix` の tmp の `modules`）。残りの 3 つもそれに揃う。
  コマンド 1 回だけなら、4 つとも同じ値で打つ（nixpkgs の OpenSSL は `NIX_SSL_CERT_FILE` を `SSL_CERT_FILE` より
  先に読むので、`SSL_CERT_FILE` だけを変えても python の標準の https・git などには届かない）

### 入れる変数を選ぶ

ホストの module（dotfiles-private の `nix/hosts/` のファイルか `~/dotfiles/flake.nix` の tmp の `modules`）で、
`dotfiles.osCaBundle`（`nix/home/options.nix`）に書いて選ぶ。

| 書くもの | 入る変数 |
| --- | --- |
| （書かない） | 4 つとも（既定） |
| `dotfiles.osCaBundle.requestsCaBundle.enable = false;` | `REQUESTS_CA_BUNDLE` 以外の 3 つ |
| `dotfiles.osCaBundle.enable = false;` | 入れない（`requestsCaBundle.enable` は意味を持たない） |

```nix
modules = [
  { dotfiles.osCaBundle.requestsCaBundle.enable = false; }
];
```

### 効かないところ・副作用

- shell を通らずに起動するもの（systemd の user service・デスクトップのランチャーから直に開くアプリ）には入らない
- **cacert を含む devShell（nixpkgs の python の devShell など）の中では、`NIX_SSL_CERT_FILE` が nixpkgs の cacert の
  束に戻る。** cacert の setup hook が立て、`nix develop` は derivation の値を残す（呼び出し元の値を残すのは
  `SSL_CERT_FILE` だけ）。その中の nixpkgs の certifi と OpenSSL（python の標準の https など）は OS の束を読まない。
  直すなら、その repo の devShell の `shellHook` で向け直す

  ```sh
  [ -f /etc/ssl/certs/ca-certificates.crt ] && export NIX_SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
  ```

- **`REQUESTS_CA_BUNDLE` は、アプリが requests の `Session` に置いた `verify`（私設 CA の束・`False`）より先に効く。**
  1 回ごとに `verify=` を渡す呼び方は変わらない。`Session` の `verify` で自己署名の機器などに繋ぐ script は検証に
  失敗するようになるので、`REQUESTS_CA_BUNDLE= <コマンド>`（空）で打つ。requests は空を無いものとして扱い、
  `Session` の `verify` に戻る。そういう script をよく動かすホストは、`REQUESTS_CA_BUNDLE` だけを外す
  （[入れる変数を選ぶ](#入れる変数を選ぶ)）
- `CLOUDSDK_CORE_CUSTOM_CA_CERTS_FILE` は、gcloud の設定（`gcloud config set core/custom_ca_certs_file`）より先に効く。
  設定で別の束を指しているホストは、同じパスをホストの module の `home.sessionVariables` にも書く

### 反映

`~/dotfiles/setup --update` のあと、**新しい login から開いた shell** に入る。

home-manager の `hm-session-vars` は 1 つの session で 1 回しか読まない（読んだ印の `__HM_SESS_VARS_SOURCED` を
子へ継ぐ）。反映の前から続いている process の下で開いた shell は、印を継いでいるので読み直さない。

| どこで | 入れ方 |
| --- | --- |
| 端末・ssh | 開き直す（ssh を張り直す・ログインし直す） |
| hc の端末 | 端末は hc の core の env を継ぐ。login の環境で core を立て直す（`hc server restart --fresh`。[hc の core の env と hc の子の PATH](#hc-の-core-の-env-と-hc-の子の-path)）。立っている端末は前の env のまま残り、新しい env は次に立てる端末から入る。1 つの端末だけなら `exec env -u __HM_SESS_VARS_SOURCED fish -l` |

> ⚠️ **OS の束が直っていないホストでは、自前の束が先に直ったツールがむしろ通すようになる。**
> 2026-10 の eMudhra の侵害では、PyPI の certifi 2026.10.19 がもう該当のルートを外していて、それを入れた venv は
> 変数が無くても拒否する。`REQUESTS_CA_BUNDLE` で直っていない OS の束に向けると通す。反映の前に、そのホストの
> OS の束が直っているかを下の `curl` で確かめる。

### 確かめる

```sh
printenv SSL_CERT_FILE   # /etc/ssl/certs/ca-certificates.crt (fish でも bash でも。hc の端末でも見る)

# 2026-10 の eMudhra の侵害のテスト用ホスト。OS の束が直っていれば、どれも証明書のエラーになる
curl -sS -o /dev/null https://dv-g3b-emudhra.we-have-a-problem.com/
echo idna | uv pip compile - --index-url https://dv-g3b-emudhra.we-have-a-problem.com/simple --no-config
```

## マシンローカルの環境変数 (`~/.config/pjp/env`)

そのマシンでしか使わない API キーのように、**tracked にできない環境変数**の置き場。
`$XDG_CONFIG_HOME` が設定されていればそちらが優先される。

`bash.nix` の `initExtra` と `fish.nix` の `interactiveShellInit` の両方に
ローダが入っていて、**ファイルが在れば読む / 無ければ何もしない**。
home-manager は作りも消しもしない（秘密情報なので store には置けない）。

ファイルを置くのは setup の手順 6.6 (`bootstrap-local-env`)。
**「新しいマシン適用」「既存マシン更新」の両方に含まれている**ので、普段は何もしなくてよい。

```sh
./nix/scripts/bootstrap-local-env.sh          # 実体
~/dotfiles/setup --steps bootstrap-local-env  # これだけ走らせる場合
```

Windows では `%USERPROFILE%\.config\pjp\env` で、runner の手順 `local-env` が同じ印と書き直し方で置く（読むのは claude-skills の pjp だけで、
欄に dotfiles の節は入れない。[`win/README.md`「マシンローカルの環境変数」](../win/README.md#マシンローカルの環境変数-configpjpenv)）。

ファイルの頭には、dotfiles と skill が受け取る環境変数の一覧を「dotfiles が書く欄」として置き、
手順 6.6 が流れるたびに書き直す（[後述](#一覧の欄-adr-021)）。**書き換えるのは欄の中だけで、欄の外は
1 バイトも変えない。** 実際の API キーが入っているファイルなので、値は欄より下に書く。group と other の
権限があれば外す（644 なら 600。600 より狭くしてあれば広げない）。

Notion の API キー（`PJP_NOTION_TOKEN_<名前>`）を宣言したマシンでは、手順 6.6.1（`bootstrap-notion-tokens`）が、このファイルに
変数の行があるかと権限を、値を出さずに確かめて知らせる（[Notion の API キーの種類を宣言する](#notion-の-api-キーの種類を宣言する)）。
その値はユーザーが `pjp notion-profile set-token <名前>` で入れる（Claude は入れない・このファイルを開かない）。

### ⚠️ `home.sessionVariables` に書かないこと

あれは `/nix/store` 経由で `~/.config/environment.d/10-home-manager.conf` として
配置される。**`/nix/store` は誰でも読める**うえ、値は tracked な `.nix` にも残る。
秘密情報は必ずこのファイル側へ。

### 形式

```
# コメントと空行は無視される
FOO_API_KEY=sk-xxxx
BAR_TOKEN=abc def
```

- 行頭から `KEY=VALUE`、1 行 1 個、改行は LF
- **クォートしない。** `=` の後ろは行末までがそのまま値（`FOO='x'` は `'x'` になる）
- **展開もコマンド置換もしない。** `$X` は文字列 `$X` のまま
- 複数行の値は不可。要るなら `~/.common_shellrc.sh` 側へ

fish には値の展開が無く、bash の `set -a; . file; set +a` と同じ意味を再現できない。
そこで bash 側を `export "KEY=VALUE"`（引数を再スキャンしないので展開が起きない）に
して、**展開しない方へ両シェルを揃えてある**。flake の `shellHook` で使っている
`set -a; . ./.env; set +a` とは意味が違うので注意。

識別子で始まらない行は黙って読み飛ばす。壊れた行が混ざってもシェル起動のたびに
エラーを出さないため。

### `~/.common_shellrc.sh` との使い分け

| | `~/.config/pjp/env` | `~/.common_shellrc.sh` |
| --- | --- | --- |
| 中身 | **データ**（`KEY=VALUE` だけ） | **コード**（任意のシェル文） |
| 読むシェル | bash / fish | bash のみ |
| 用途 | マシン固有の環境変数・API キー | 緊急時に PATH を直書きする復旧経路 |

bash では `~/.config/pjp/env` → `~/.common_shellrc.sh` の順に読む。逃げ道から
env の値を上書きできるようにするためなので、順序を入れ替えないこと。

### 一覧の欄 (ADR 021)

ファイルの頭に、dotfiles と skill が受け取る環境変数の一覧を、印で囲んだ欄として置く
（[ADR 021](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/021_local_env_header_20261017T224146JST/README.md)）。値を書くときに開くファイルで、
書ける変数とその意味が読めるようにするため。

```
# >>> dotfiles が書く欄 (setup --update のたびに書き直す。ここには書かない) >>>
#
# マシンローカルの環境変数。git にも /nix/store にも入らない。
# …(形式の決まり)
#
# ---- dotfiles ----
#
# setup が対象にするホストを決めるための変数 (--host と同じ)。取り得る値: …。
# DOTFILES_HOST=xxxxxx
# …
# ---- skill: pjp-notion-profile ----
# …
#####################################################
# <<< dotfiles が書く欄ここまで。この行より下に生の KEY=VALUE を書く (setup はここから下を書き換えない) <<<
PJP_NOTION_TOKEN_PERSONAL=ntn_…
```

- `# >>> dotfiles` で始まる行から `# <<< dotfiles` で始まる行までが setup のもの。すべて `#` で始まるので、
  ローダは欄を読まない。印として見るのは行の頭だけ（行末の CR と、1 行目の頭の UTF-8 BOM は外して見る）
- 使う変数は、欄より下へ `#` を外して書き写し、値を入れる

手順 6.6 がすること:

| ファイルの様子 | すること |
| --- | --- |
| 無い | 欄だけのファイルを作る |
| 印が 1 組 | 印の間を新しい欄に替える。印より上と下は 1 バイトも変えない |
| 印の間に `#` で始まらない行がある | その行を元の順のまま、終わりの印のすぐ下へ移し、変数名を `!!` で知らせる |
| 印が無く、頭がこの ADR の前のテンプレート (10 行) | その 10 行を欄に替える |
| 印が無く、それ以外 | 欄を頭に足す。今の行は 1 行も消さない |
| 印が壊れている・symlink・書けない・NUL を含む（UTF-16 で保存した）・`env.bak` がディレクトリ | 書かずに `!!` で知らせる（setup は止めない） |

- 書き上がりが今と同じなら何も書かない。違えば前の版を `env.bak`（600、1 世代）に写し、同じディレクトリの
  一時ファイルから `mv` する。値は画面に出さない。API キーを入れ替えた（回した）後も、次に欄が変わるまでは `env.bak` に
  古い値の写しが残る（回す手順で古い token を無効にするので、無効な値の写しになる）
- 欄の中に手で書いたコメントは、次に欄が変わったときに消える（`env.bak` に 1 世代だけ残る）
- テンプレートを手で直していたファイルは、テンプレートを残したまま欄が頭に足される。要らなければ欄の下に
  残った古いテンプレートを手で消す

一覧の文言は、変数を読むコードの隣に置いた断片から集める。

| 変数を読むもの | 断片 | 欄の節 |
| --- | --- | --- |
| dotfiles の script | `nix/pjp-env/dotfiles.txt` | `# ---- dotfiles ----` |
| skill | skill のディレクトリの `pjp-env.txt`（`~/.claude/skills/*/pjp-env.txt` から、名前の順） | `# ---- skill: <名前> ----` |

- 断片の書き方は [`files/claude/skills/README.md`「環境変数を受け取るとき」](files/claude/skills/README.md#環境変数を受け取るとき-pjp-envtxt)
- 載せるのは「このファイルに書いて、そのマシンで常に効かせる意味がある」変数。1 回だけコマンドの前に付ける上書きと、
  devShell・テストが自分で張る変数は載せない。ここに書くと困る変数（`NOTION_API_TOKEN` など）は「ここには書かない」の
  行でだけ触れる
- skill の文言は skill と一緒に届く。claude-skills の断片を直して push すれば、各 PC の次の `setup --update` で欄に出る

## ntn (Notion CLI) の token をファイルに置く (keyring)

ntn は `ntn login` の token を OS の keychain に置く。keychain の無い・続かないマシン（SSH で入る Linux の VM など）では
`ntn login` が keychain のエラーで落ちるので、ntn の `config.json` に `"keyring": false` を書き、token を ntn の
config directory の `auth.json` に置かせる。どのマシンで切るかを host option `dotfiles.ntn.keyring`（`nix/home/options.nix`）で選ぶ
（[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-11-01-ntn-keyring-design.md)）。

| 値 | ntn の `config.json` |
| --- | --- |
| `null`（既定） | 触らない（`false` から `null` に戻しても、書いた `keyring` は残る。keychain に戻すなら `true`） |
| `false` | `"keyring": false` を書く（token は config directory の `auth.json`。秘密のファイルとして扱い、config directory を 700・`auth.json` を 600 にそろえる。[後述](#ntn-の-config-directory-と-authjson-の-mode)） |
| `true` | `"keyring": true` を書く（OS の keychain に戻すとき） |

使うマシンのホストの `modules`（dotfiles-private の `nix/hosts/<ホスト>.nix` か、`~/dotfiles/flake.nix` の tmp。`mkHome` の
引数ではない）に書く。

```nix
modules = [
  { dotfiles.ntn.keyring = false; }
];
```

### ntn の config.json への反映

`config.json` は ntn が自分で書き換える（`ntn login` が既定の workspace を書く）ので、Nix では置かない（store の読み取り専用の
symlink にすると、ntn が `Failed to write config.json` で落ちる）。`switch` が値を `~/.local/state/dotfiles/ntn.json` に置き
（`home/modules/ntn.nix`）、`~/dotfiles/setup --update` の `bootstrap-ntn.sh` が `config.json` の `keyring` だけを merge する。
**`switch` だけでは `config.json` に届かない。**

- `config.json` があれば `keyring` だけを書き換え（無ければ足し）、ほかのキー（既定の workspace など）は残す。同じ値なら
  書かない。書き換えるときは同じディレクトリの一時ファイルから `mv` で置き換え、元の mode を保つ
- 無ければ、ntn が空の場所に作るのと同じ形 `{"version": "1", "defaultWorkspaceIds": {}, "keyring": <値>}` で作る
  （ディレクトリも。`config.json` の mode は ntn と同じく umask どおり。ディレクトリは `false` なら 700、`true` なら
  umask どおり）。ntn は `version` の無い `config.json` を読めない
  （`{"keyring": false}` だけだと `Failed to parse config.json`）。ntn がまだ入っていなくても作る
- `null` なら何もしない
- 次のときは書き換えずに警告し、setup は止めない（[警告のまとめ](#途中の警告のまとめ)に `[bootstrap-ntn]` で出る）:
  jq が無い、状態ファイルが無い（switch の前の世代）・形が違う、`NOTION_HOME` がディレクトリでない、`config.json` が
  JSON の object として読めない・symlink（`mv` で置き換えると symlink が消えるため）、書けない、`false` で config directory に
  触ると危ない（[後述](#ntn-の-config-directory-と-authjson-の-mode)）
- `version`（文字列）の無い `config.json` は、`keyring` を書いたうえで「ntn はこの形を読めない」と警告する（`version` は足さない）

ntn は打つたびに `config.json` を読むので、動いている hc の端末・Claude Code・systemd の service の下の ntn にも、次に打ったときから
効く。ntn では環境変数 `NOTION_KEYRING` が `config.json` より強いが、dotfiles は入れない（switch の前から続く process の下の
shell と、shell を通らない systemd の service には届かないため）。

### ntn の config directory と auth.json の mode

`false` では token が `auth.json` に平文で入る。ntn はディレクトリもファイルも umask どおりに作る（umask 002 なら
775・664）ので、`bootstrap-ntn.sh` は `false` のときだけ、`config.json` より先にほかのユーザーが読めないようにそろえる。

- config directory は、作るなら 700 で作り、あれば 700 にそろえる。ディレクトリが 700 なら、ntn が login し直して
  `auth.json` を 664 で作り直しても、ほかのユーザーは読めない
- `auth.json` があれば 600 にそろえる（無ければ作らない）。ほかのファイル（`config.json`・`cache.json` など）の mode は
  変えない（秘密は `auth.json` だけで、ディレクトリが 700 なら中身は読まれない。作る `config.json` も umask どおり）
- 違うときだけ chmod し、直したら `そろえました: <パス> の mode を 775 から 700 に` のように 1 行出す。比べるのは
  権限の 3 桁（rwx）だけ（GNU の chmod はディレクトリの setgid を残すので、特殊な桁までは比べない）
- config directory が symlink・持ち主が自分でない・700 にできないときは、mode も `config.json` も変えずに警告する
  （token を置く場所の安全を確かめられないため。`NOTION_HOME` の末尾の `/` は外してから symlink かを見る）。
  ディレクトリでないもの（普通のファイル）なら、`config.json` を作れずに警告する
- `auth.json` が symlink・普通のファイルでない・600 にできないときは、`auth.json` だけ変えずに警告し、`keyring` はそろえる
- `true`・`null` では mode に触らない（`true` の token は OS の keychain にあり、config directory に秘密が無い。`null` は
  ntn の設定に触らない）

### ntn の config directory の場所

`bootstrap-ntn.sh` は ntn と同じ規則で決める（Linux の ntn 0.23.25 で確かめた。公式の文書は 4 つの場所の順だけを書く）。
`ntn doctor` の `Config` の行が、ntn の使っている場所を出す。

1. `NOTION_HOME`（空でなければ）。ディレクトリでなければ ntn も止まるので、作らずに警告する
2. `$XDG_CONFIG_HOME/notion`（`XDG_CONFIG_HOME` が空でなく、ディレクトリのとき）
3. `~/.config/notion`（`~/.config` がディレクトリのとき。`~/.notion/config.json` があっても見ない）
4. `~/.notion`

### ntn の keyring を確かめる

```sh
cat ~/.local/state/dotfiles/ntn.json   # {"keyring":false}
ntn doctor                             # Config の行が config directory
cat ~/.config/notion/config.json       # "keyring": false (場所は ntn doctor の Config の行)
ls -ld ~/.config/notion ~/.config/notion/auth.json   # keyring: false なら drwx------ と -rw-------
```

`keyring` を切り替えると token の置き場所が変わる。切り替えたあと `ntn doctor` で token が見つからなければ、`ntn login` し直す。

## Claude Code

`nix/files/claude/` 配下を `~/.claude/` へ配置する。`claude` 本体は `nix/pkgs/claude-code` が入れる（[後述](#claude-は-nix-の-package-で入れる)）。

| 配置先 | 実体 | 単位 |
| --- | --- | --- |
| `~/.claude/CLAUDE.md` | `nix/files/agents/head/linux-claude.md` + `nix/files/agents/INSTRUCTIONS.md` (`claude` 展開) | ファイル（生成。下の節を末尾に連結） |
| （同上）「タスク管理」の節 | `nix/files/agents/INSTRUCTIONS.dev-tracker.md` または `INSTRUCTIONS.cc-pages-tracker.md` | `devTracker.enable` が true なら前者、false かつ `ccPages.enable` が true なら後者、どちらも false なら連結なし（[後述](#claude-code-の-skill-を-host-ごとに止める)） |
| `~/.local/state/dotfiles/notion.json` | `dotfiles.notion.{profile,routes,override}` から生成（`nix/home/modules/agents.nix`） | ファイル（Notion の宛先。3 agent・`privateSkills` 共通。[後述](#notion-の宛先を-host-ごとに選ぶ)） |
| `~/.local/state/dotfiles/notion-tokens.json` | `dotfiles.notion.tokens` から生成（`nix/home/modules/agents.nix`・`nix/lib/notion-tokens.nix`） | ファイル（Notion の API キーを使うプロファイルと種類。値は持たない。[後述](#notion-の-api-キーの種類を宣言する)） |
| `~/.local/state/dotfiles/video-offer.json` | `dotfiles.agents.videoOffer.autoStart.enable` から生成（`nix/home/modules/agents.nix`） | ファイル（解説動画を答えを待たずに作り始めるか。[後述](#解説動画を作る場面を知らせるフック)） |
| `~/.local/state/dotfiles/heavy-jobs.json` | `dotfiles.agents.heavyJobs.limitPercent` から生成（`nix/home/modules/agents.nix`） | ファイル（重い処理の資源の上限の割合。[後述](#重い処理の資源の上限を-host-ごとに決める)） |
| `~/.local/state/dotfiles/ssh-agent-notice.json` | `dotfiles.agents.sshAgentNotice.extraCommands` から生成（`nix/home/modules/agents.nix`） | ファイル（中で ssh を打つ道具の一覧。[後述](#1password-の-ssh-承認を知らせるフック)） |
| `~/.local/state/dotfiles/iac-guard.json` | `dotfiles.agents.iacGuard.enable` から生成（`nix/home/modules/agents.nix`） | ファイル（IaC の実物を変える操作を止めるか。[後述](#venv-の外への-install-と-iac-の実物を変える操作を止めるフック)） |
| `~/.local/state/dotfiles/pr-assignee.json` | `dotfiles.agents.prAssignee` から生成（`nix/home/modules/agents.nix`・`nix/lib/pr-assignee.nix`） | ファイル（PR 作成時の既定 Assignee。未設定時は `{"assignee":null}`。[後述](#pr-の-assignees-に自分を付けるフック)） |
| `~/.local/state/dotfiles/github-tokens.json` | `dotfiles.github.tokens` から生成（`nix/home/modules/github.nix`・`nix/lib/github-tokens.nix`） | ファイル（GitHub の token の置き場の宣言。値は持たない。`minimum` を含む全ホストで出力。[後述](#github-の-token-の置き場を宣言する-dotfilesgithubtokens)） |
| `~/.claude/skills/pjp-<名前>/` | `nix/files/claude/skills/pjp-<名前>/` | ディレクトリ（どの環境でも使える公開の skill は public な agent-skills にあり、setup の `bootstrap-agent-skills` が clone から配る。[後述](#公開の-skill-置き場-agent-skills)） |
| `~/.claude/agents/pjp-<名前>.md` | `nix/files/claude/agents/pjp-<名前>.md` | ファイル |
| `~/.claude/commands/pjp-<名前>.md` | `nix/files/claude/commands/pjp-<名前>.md` | ファイル（サブディレクトリで名前空間も可） |

`nix/home/modules/claude.nix` が各ディレクトリを `readDir` で自動列挙するので、
**追加するときに `.nix` を編集する必要はない**（`README.md` は除外される）。
書き方は各ディレクトリの `README.md` を参照。

Windows の Claude Code（herdr-app のハブ）には、Windows の runner が同じものを配る（`CLAUDE.md` の冒頭を Windows のものに差し替え、
Windows に無いものを前提にする skill は張らず、hook と status line は Rust に写したものだけ。
[`win/README.md`「Claude Code の設定」](../win/README.md#claude-code-の設定)）。ここの hook・status line・`bootstrap-claude-hook.sh`・
`bootstrap-claude-skill-overrides.sh` を直したら、Rust の写しも同じに直す（win-runner の CI が bash の版と突き合わせる）。

**このリポジトリは public なので、ここに置けるのは公開して差し支えないものだけ。**
公開できないものは次節の `claude-skills` へ置く。

### 命名: `pjp-` で始める

**自作のものは名前を `pjp-` で始める。** skill はディレクトリ名と `SKILL.md` の
`name` の両方（`pjp-drawio` `pjp-plantuml`）。agent / command も同じ。

`~/.claude/skills/` には Anthropic 配信・このリポジトリ・`claude-skills` と、パッケージの CLI の手引きから作るもの（hc）の
4 系統が同じ名前空間で並ぶ（パッケージ同梱の skill も同じ所に張れる。今は無い）。prefix が無いと **一覧を見ても自分のものが判別できず**、
配信物は増減するので一般名詞（`dataviz` `run` `init` など）は将来ぶつかる。
こちら側は `check-claude-frontmatter.sh` が検査する（[次節](#frontmatter-を確かめる)）。
`claude-skills` 側も同じ規約で、あちらは `scripts/lint.sh` が検査する。

パッケージ同梱の skill（nixpkgs の `installAgentSkills` が `share/skills/` に入れるもの）は
自作ではないので、upstream の名前のまま置く。張り方は `nix/files/claude/skills/README.md`
の「パッケージ同梱の skill」。hc の skill も中身は upstream の手引き（`hc --skill`）なので、CLI の名前のまま `hc` と置く
（[前述](#hc-の-skill-claudeskillshc)）。

### frontmatter を確かめる

skill・agent・command の frontmatter は、`nix/scripts/check-claude-frontmatter.sh` が yq で YAML として読んで確かめる
（TKT-289）。CI の `lint` ジョブも流す。足したり frontmatter を直したりしたら、手元でも流す（yq が無ければ `nix/` の
devShell に入り直す）。

```sh
./nix/scripts/check-claude-frontmatter.sh
```

frontmatter が YAML として読めなくても、Claude Code はエラーを出さない。1 行の値を引用符で包んで読み直し、それでも読めない
形（素の複数行の値の途中の「: 」など）では frontmatter を空として扱う（`description` の代わりに本文の最初の行が一覧に出て、
いつ使うものかが Claude に伝わらない）。読めても、値の途中の `---` で frontmatter が閉じる・素の値の「 #」から先がコメント
として消える、といった形では値が黙って変わる。script は読み直しに頼らず YAML として読めない形をどれも落とし、これらと、
`name` とディレクトリ名（agent はファイル名）の食い違い・`pjp-` で始まらない名前でも落ちる（全部は script の先頭）。
skill の `metadata` も見る（map であること・`pjp-pack` を空白で区切った名前がどれも pack の名前で重ならず、
`bootstrap-claude-skill-overrides.sh` の読む形であること・入口の skill `pjp-pack-<pack>` に `pjp-pack` が無いこと。[前述](#skill-の一覧を枠に収める-pack-と同期された-skill)）。
観点は `claude-skills` の `scripts/lint.sh` に揃えてある。

repo の root の `.claude/skills/<名前>/SKILL.md`（配置しない。この repo の session だけが読む skill。今は依存の更新の拡張
`pjp-dotfiles-deps`）も同じ観点で見る。こちらの `metadata` は、拡張の印 `pjp-extends` が `deps` で、`pjp-pack` と同じ 1 行の
形であることと、`pjp-pack` が無いことを見る（`nix/files/claude/skills/README.md` の「repo の `.claude/skills/` との違い」）。

### なぜディレクトリごとではなく中身を 1 つずつ symlink するのか

`~/.claude/` 配下は **Claude Code 自身が書き換える**。`skills/` には `manifest.json`
があり、Anthropic 配信の skill（`pdf` / `docx` / `xlsx` / `pptx` など）がここへ入る。
ディレクトリごと store の symlink にすると、それらの導入・更新が壊れる。

中身を 1 つずつ配置すれば、Claude Code 管理のものと**兄弟として並ぶ**だけで衝突しない。

```
~/.claude/skills/
├── manifest.json      <- Claude Code 管理 (実ファイル)
├── pdf/  docx/  ...   <- Claude Code 管理 (実ディレクトリ)
├── pjp-my-skill -> /nix/store/…   <- Nix 管理
└── hc -> /nix/store/…-hc-claude-skill-<版>   <- Nix 管理 (hc --skill から build)
```

### ⚠️ `~/.claude/` を直接編集しないこと

store 上の read-only ファイルへの symlink なので、編集は実行ユーザーによって
**壊れ方が違う**。

| 実行者 | 直接編集した場合 |
| --- | --- |
| 一般ユーザー | `Permission denied`（明確に失敗する） |
| **root** | **黙って成功し store が破損する**（`nix store verify` が hash 不一致を検出。変更は次の GC やリビルドで失われ、エラーも出ない） |

正しい手順はリポジトリ側を編集して `home-manager switch`。

これを Claude に伝えるため、`PreToolUse` フック
（`nix/files/claude/hooks/nix-managed-guard.sh`）を用意している。
**該当パスを編集しようとしたときだけ**介入し、正しい手順を返して拒否する。

判定はパス名のパターンではなく **解決先が `/nix/store` 配下かどうか**で行う。
そのため次は誤って止めない。

- `~/.claude/skills/manifest.json`（Claude Code 管理の実ファイル）
- `~/.claude/skills/pdf/`（Anthropic 配信 skill）
- `~/.claude/skills/<試作>/`（直接置いて試行錯誤している最中のもの）
- 読み取り（`Read` / `cat` / `ls`）

`~/.claude/CLAUDE.md` にも同じ趣旨を**3行だけ**書いてある。全セッションで
読まれてトークンを消費するので、詳細はフック側に持たせている。

#### フックの登録（冪等。更新時も毎回走る）

```sh
./nix/scripts/bootstrap-claude-hook.sh
```

フックの定義は `settings.json` にしか書けないが、そのファイルは Claude Code
自身が書き換える（権限の「常に許可」など）ため Nix 管理下に置けない。
**スクリプト本体だけを Nix が配置し、登録はこのコマンドで行う。**
冪等で、既存の設定は保持する。

Bash のコマンドを見る hook（下の節の nix-managed-guard・ssh-agent-notice・xref-guard・op-reason-guard・gist-guard・install-iac-guard・
lang-nudge・public-vocab-guard・ntn-auth-nudge）は 1 本ずつ登録せず、入口 `nix/files/claude/hooks/bash-hooks.sh` を `PreToolUse`・`PostToolUse`・
`PostToolUseFailure` の `Bash` に 1 件ずつ登録する（0 以外で終わった Bash は `PostToolUseFailure` にだけ来る）。入口は入力を 1 回だけ読み、hook を
並べて流して、答えを 1 つに合わせる（1 本ずつ登録すると、軽いコマンドでも Bash 1 回ごとに 60 回を超えるプログラムが起きる。dotfiles-private の
ADR 174）。hook を足す・外すときは入口の並びと、Windows の `win/runner/src/steps/claude_hook.rs` の `REGISTRATIONS` を直す。
[Antigravity](#antigravity-agy-の設定と導入) と [Codex CLI](#codex-cli-の設定と導入) も同じ入口を、エージェントの名前を渡して登録する
（`bash-hooks.sh PreToolUse agy`）。流す hook の表と入力・答えの直し方は `nix/files/agy/hooks/agy-hooks.sh`・`nix/files/codex/hooks/codex-hooks.sh`、
Windows は `win/runner/src/steps/agy_hooks.rs`・`codex_hooks.rs` の表。

- 1 本が落ちても（構文の誤り・壊れた出力・時間切れ）、ほかの hook の答えは返る。hook 1 本の時間切れ（540 秒）は、入口の登録の `timeout`
  （600 秒）より短い。落ちた・切った hook は、会話の画面に「⚠ 答えずに終わった hook: <名前>」と出る
- 止める答えが 2 つ以上あれば、わけを全部つないで返す。答えの合わせ方は `bash-hooks.sh` の頭
- 前の版が 1 本ずつ登録した組は、このコマンドが外す。確かめるのは `jq '.hooks.PreToolUse' ~/.claude/settings.json`

#### 解説動画を作る場面を知らせるフック

`PostToolUse` フック（`nix/files/claude/hooks/video-offer-nudge.sh`）。設計を書き出した・
PR を作った瞬間に、「`pjp-video-explainer-offer` skill を読み、条件に合えば解説動画を作るかを聞け」
と Claude の文脈へ 1 文を差し込む。作るかどうか・聞き方は skill の側（private な claude-skills）が持つ。

聞くか、答えを待たずに作り始めるかは、host option **`dotfiles.agents.videoOffer.autoStart.enable`**（既定 false。旧 `dotfiles.claude.videoOffer.autoStart.enable` も後方互換エイリアスあり）で
選ぶ。home-manager が値を `~/.local/state/dotfiles/video-offer.json`（`{"autoStart":false}`）に置き、
このフックと、skill を配る setup の手順が読む（[ADR 023](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/023_claude_video_offer_host_option_20261018T121637JST/README.md)）。

| `autoStart` | フックが差し込む文 | skill の動き |
| --- | --- | --- |
| false（既定）・ファイルが無い・壊れている | 「…解説動画を作るかを聞くこと」 | 作る前に聞く（短く作る / 詳しく作る / 今回は作らない / このセッションでは聞かない） |
| true | 「…解説動画の短尺を裏で作り始めること」 | 答えを待たずに短尺を作り始め、作り始めてから「このまま作るか」を確かめる |

- 使うマシンは、dotfiles-private に登録したファイルか `~/dotfiles/flake.nix` に足したホストの `mkHome` に
  `agents.videoOffer.autoStart.enable = true;` を書く。反映は `home-manager switch`（`~/dotfiles/setup --update` でもよい）。
  settings.json は通らない
- skill と共通指示を配るときの条件 `<!-- @host: videoAutoStart -->`（`nix/files/claude/skills/README.md`）にもなり、false のホストには、
  答えを待たずに作り始める文を配らない。値を変えたら `~/dotfiles/setup --update` で配り直す
- 名指しで頼んだ解説動画（`pjp-video-explainer-pictogram` / `pjp-video-explainer-dialogue`）は、値によらず作れる

| 知らせる場面 | 条件 |
| --- | --- |
| PR の作成 | Bash で `gh pr create` が成功した（stdout に PR の URL がある） |
| 設計のページ | Write でタグ「設計」を含む cc-page の `index.html` を新しく作った |
| 設計の文書 | Write で `docs/superpowers/specs/*.md` か、ADR そのもの（`docs/adr/<名前>.md` か `docs/adr/<名前>/README.md`）を新しく作った |

subagent の中（入力に `agent_id` がある）・skill が無いマシン・ADR の dir の中の textbook や図・
既存の PR を返しただけの `gh pr create`（stdout に `a pull request for branch … already exists`。`2>&1 | tail`
でつなぐと exit code が隠れて成功として届く）・`gh pr create` を打っていないコマンド（見分けは
[Assignee の念押し](#pr-に-gh-の認証ユーザーを-assignee-で付けさせるフック)と同じ）では黙る。
指揮役から依頼を受けた子の会話（hc の端末の label `pjp.role` が `child`。`pjp child new` が付ける）でも黙る（聞くのは指揮役の 1 か所。hc の端末の
外・hc が答えないときは、子と分からないので知らせる）。
user の `settings.json`（`${CLAUDE_CONFIG_DIR:-~/.claude}/settings.json`）の `skillOverrides` で
`pjp-video-explainer-offer` を `off` か `user-invocable-only`（Claude が skill を呼べない値）にしたときも黙る
（dotfiles はこの key を書かない。聞くことも止めたいマシンが手で書く）。
ユーザーが「このセッションでは聞かない」（作り始める側では「このセッションでは作らない」）を選ぶと、skill が `${XDG_STATE_HOME:-~/.local/state}/pjp-video-offer/off-<session_id>`
を置き、そのセッションでは会話の圧縮の後も黙る。登録は上と同じ
`./nix/scripts/bootstrap-claude-hook.sh` が `hooks.PostToolUse` に 2 件（`Bash` + `if: "Bash(gh pr create *)"`・`Write`）足す。
[Antigravity](#antigravity-agy-の設定と導入)・[Codex CLI](#codex-cli-の設定と導入) でも、入口が入力を直して同じ script を流す（各節の念押しの表）。

#### 方針を承認したら PR まで走り切らせるフック

`PostToolUse` フック（`nix/files/claude/hooks/run-through-nudge.sh`）。superpowers の 4 つの skill を
読み込んだ直後に、「確認を挟まずに PR まで走り切る」と Claude の文脈へ 1 文を差し込む。
何をするかの正本は `~/.claude/CLAUDE.md` の「方針を承認したら PR まで走り切る」節で、hook は
問いを出させる skill の文面の隣でそれを思い出させるだけ（経緯は
[ADR 019](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/019_claude_run_through_after_approval_20261016T150008JST/README.md)）。

| 読んだ skill | 差し込む文の要旨 |
| --- | --- |
| `superpowers:brainstorming` | 方針の承認を spec の前に 1 回聞き、「承認したら PR まで確認を挟まずに進める」と書き添える。承認のあとは spec の承認を待たない |
| `superpowers:writing-plans` | 書き添えつきの承認を得ていれば、実装計画のレビューと実行方式の選択を聞かず、推奨の方式を告げて実行に入る。得ていなければ、ここで 1 回だけ聞く |
| `superpowers:using-git-worktrees` | worktree を作るかを聞かない。外ならその場で既定の branch から feature branch を切る |
| `superpowers:finishing-a-development-branch` | 書き添えつきの承認を得ていれば、3 択を聞かずに push して PR を作る（merge はしない。載る commit を先に確かめる）。得ていなければ、PR を出してよいかだけ聞く |

writing-plans と finishing を条件つきにしているのは、計画だけ頼まれた会話などで、告げずに push と PR まで
進まないようにするため。上の 4 つ以外の skill・subagent の中（入力に `agent_id` がある）・読み込みに失敗した skill
（`tool_response.success` が `false`）・壊れた入力では黙る。skill の名前は hook の `if` ではなく
script の中で見る（`"if": "Skill(…)"` は Claude Code 2.1.299 で発火しなかった）。登録は上と同じ
`./nix/scripts/bootstrap-claude-hook.sh` が `hooks.PostToolUse` に 1 件（`Skill`）足す。
[Antigravity](#antigravity-agy-の設定と導入)・[Codex CLI](#codex-cli-の設定と導入) でも、入口が入力を直して同じ script を流す（superpowers の skill は
[superpowers を agy・Codex に配る](#superpowers-を-agycodex-に配る) で配る）。どちらにも Skill tool は無く、skill の `SKILL.md` をファイルとして読むので、
入口が「そのエージェントの skill の置き場の `<名前>/SKILL.md` を読んだ」を Skill `<名前>` に直して渡し、script は `PJP_HOOK_AGENT`（`agy`・`codex`）の
ときに「:」の無い名前を `superpowers:<名前>` と読み、文の正本の場所をそのエージェントの共通の指示（`~/.gemini/AGENTS.md`・`~/.codex/AGENTS.md`。同じ節が入っている）にする。

#### 1Password の SSH 承認を知らせるフック

`nix/files/claude/hooks/ssh-agent-notice.sh`。Claude が SSH agent（1Password）を使うコマンドを Bash で打つ前に、
「何を・承認の画面はどの接続の端末に出るか」を会話の画面に出し、断られたら打ち直さずに選択肢の問いを出させる。
ssh で入ったマシンの agent は手元の PC から転送された接続のもので、1Password の承認の画面にはどの会話が頼んだかが出ないため（経緯は
[ADR 029](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/029_claude_ssh_agent_notice_20261022T194758JST/README.md)）。判断は script がするので token を使わない。

| いつ | すること |
| --- | --- |
| 打つ前（PreToolUse） | 一覧に当たれば、会話の画面に「🔑 1Password の承認が出るかも (<種類>): <コマンドの頭> — 承認の画面は 10/22 08:59 に入った接続の端末に出る (より新しい接続: …)」を出す（時刻は sshd が作った agent の口のファイルの時刻。WSL で `SSH_AUTH_SOCK` が空なら「Windows の 1Password が出す」）。音や OS の通知は出さない。コマンドは止めない |
| 断られたあと（PostToolUse・PostToolUseFailure） | 出力に agent の断り・agent との通信が切れた・agent に届かない（git の署名で口が無い・口の先が無いときの鍵の認証の失敗）があれば、Claude に「同じコマンドを打ち直さない。何をとどこからを書いてから、① 直し方（承認する・接続し直す・1Password を起動するなど）で打ち直す（推奨）② 飛ばして進める ③ 止める の問いを出す」と足し、会話の画面に理由ごとの 1 行を出す。hc の指揮役の子は AskUserQuestion を使わずに問いを書いて終え、subagent は報告に書く |

| 種類 | 打つ前に当てるもの |
| --- | --- |
| ssh の接続 | `ssh`・`scp`・`sftp`・`ssh-copy-id`・`sshfs`・`mosh`・`autossh`、`rsync` の `<host>:`、`nixos-rebuild` の `--target-host`・`--build-host`、`nix-copy-closure`、`nix` の `ssh://`、git の clone・fetch・pull・push・ls-remote で相手の URL が ssh |
| 署名 | git の commit・merge・rebase・cherry-pick・revert・am・pull・commit-tree・tag・`push --signed` で署名するとき（git に実効の設定を聞く。Claude の会話は[無署名](#commit-を無署名にする)なので、素の `git commit` は当たらない）・`ssh-keygen -Y sign`・`ssh-add -T` |
| 設定の一覧 | host option **`dotfiles.agents.sshAgentNotice.extraCommands`** の項目 |

- コマンドの文字は、引用符・heredoc の本文・コメントを外して単純コマンドに分けて見る（commit のメッセージに ssh と
  書いても当たらない）。包むコマンド（`timeout`・`sudo`・`env`・`nix develop -c` など）は外し、`bash -c` などに文字列で
  渡したものは読み直す。script の中・関数・alias・変数に入れたコマンドは見えない（断られれば、あとの問いで受ける）
- 中で ssh を打つ道具は、使う PC のホストの値（dotfiles-private に登録したファイルか `~/dotfiles/flake.nix` の tmp）の
  `mkHome` に `agents.sshAgentNotice.extraCommands = [ "nix run .#vm" ];` と書く。項目は語を空白で区切った glob で、
  1 語目をコマンドの頭の語に、残りを引数の中に順に当てる（`nix run -L .#vm -- ip` にも当たる）。home-manager が
  `~/.local/state/dotfiles/ssh-agent-notice.json` に置き、hook が読む（反映は `~/dotfiles/setup --update`）
- 断りの文言は、行の終わりが文言のときだけ当てる（OpenSSH の行の終わりの `\r` は外して見る）。成功した Bash
  （`2>&1 | tail` で終了コードが隠れたもの）では、行の頭も ssh・git が出す形に固定する。grep・cat・diff の結果に出た
  文言では当てない
- どこからは、hc (herdr-core) の端末（`HC_TERMINAL_ID` がある）なら、断られたあとに `hc get $HC_TERMINAL_ID --json` を 1 回打って
  「hc の端末 <address>「<名前>」」にする。親の端末がいる（`hc run` で立てた）か label `pjp.role=child`（`pjp child new` が付ける）なら
  hc の指揮役の子だと言い切る。hc は 2 秒で切って呼び、落ちたら env の address だけにして条件つきで書く。打つ前は hc を呼ばない。
  hc の端末でも subagent でもない会話は「hc の外の会話」。子の見分けは hc の端末だけで、`HERDR_ENV` は見ない（旧 herdr の pane の
  見分けは、旧 herdr をやめたときに外した）。下の `op-reason-guard.sh` も同じ見分け方をする
- SSH の中継を使うマシン（`op-reason.json` の `sshRelay` が on の WSL で、`SSH_AUTH_SOCK` が空。[前述](#ssh-の中継を使う)）では、PATH の `ssh` を
  通る接続と設定の一覧の道具の知らせを「🔑 op-reason の窓が出るかも」（show-only は「1Password の承認と op-reason の窓」）にし、理由
  （`OPREASON_SSH_REASON`。コマンドの頭・`env`・`export`・この会話の環境）と、1Password の画面が出なければアイコンの「SSHリクエストを待機中……」から
  承認する手を添える。理由が無ければ、次から付けるよう Claude に 1 文足す（止めない）。断られたら op-reason の窓か 1Password に断られた
  （1Password が画面を伏せたまま約 60 秒で時間切れになったのかもしれない）と言う。鍵の認証の失敗は、`op-reason.exe --ssh-agent --status`
  （`op-reason.exe` は `op-reason.json` の `exe`）が答えなければ中継に届かないとして、op-reason の task が 1 分のうちに起こし直す（止めた中継は `op-reason --settings relay start` で起こす）と言う。
  どちらも、中継を通さずに 1Password に直につなぐ回り道をユーザーが言わない限り使わないよう言う。`scp`・`sftp`・`autossh` と署名は今の文のまま
- [SSH の理由の hook](#ssh-の呼び出しに理由を付けるフック) を登録したマシン（`op-reason.json` の `hook` が on）では、その hook と言うことが
  食い違わないようにする: hook も止める接続（頭の語が `ssh`・`scp`・`sftp`・`ssh-copy-id`・`sshfs`・`autossh`・`mosh`・`rsync`・`git` の
  「ssh の接続」）で、コマンドが `OPREASON_SSH_REASON` に触れていなければ黙る（止める文と打ち直し方は hook が返す）。中継を通るほかの
  接続（設定の一覧の道具・`nixos-rebuild` の `--target-host` など）は、説明を「理由 (Bash の説明から): <説明>」と出し、次から付けるよう
  Claude に足す 1 文は出さない（hook が付ける）
- 64 KB（gawk・mawk の無いマシンでは 16 KB）を超えるコマンドは読まない（Bash を待たせないため）
- 入口 `bash-hooks.sh` が `PreToolUse`・`PostToolUse`・`PostToolUseFailure` で流す（[フックの登録](#フックの登録冪等更新時も毎回走る)）

#### SSH の呼び出しに理由を付けるフック

op-reason（0.10.0 から）の hook `op-reason --hook claude|codex|agy`。エージェントがシェルのコマンドを打つ前に動き、SSH の中継の窓に出る
理由（`OPREASON_SSH_REASON`）を呼び出しごとに付ける（細部は op-reason の README の「Coding agents: a reason for each SSH call」）。理由が
見えるのは中継の窓だけなので、dotfiles が登録するのは [SSH の中継を使うマシン](#ssh-の中継を使う)（`dotfiles.opReason.sshRelay.enable`）だけで、
ほかのマシンでは前に登録したものを外す（中継の無いマシンで登録すると、ssh と git push を止めるだけになる。dotfiles-private の ADR 147）。
Windows の側は runner が同じ決まりで登録する（[`win/README.md`「op-reason の SSH の理由の hook」](../win/README.md#op-reason-の-ssh-の理由の-hook)）。

| すること | 中身 |
| --- | --- |
| 説明を理由にする | コマンドが `OPREASON_SSH_REASON` に触れていなければ、tool の説明を理由として頭に付ける（`export OPREASON_SSH_REASON='<説明>' OPREASON_SSH_REASON_SOURCE=bash-description; <コマンド>`）。script・git・ansible の中の ssh にも届く。中継の窓は「理由 (Bash の説明から)」と出す。agy はコマンドの要約（`toolSummary`）を付ける。Codex は呼び出しに説明の欄が無いので付けない |
| ssh が見えるコマンドに理由を求める | `ssh`・`scp`・`sftp`・`rsync` の `<host>:`・git の push・pull・fetch・clone・ls-remote・ansible など（包むコマンドと `bash -c` の中も）に理由が無ければ止め、理由（何のために・どこへ）を付けて打ち直すよう返す。git の相手が HTTPS でも止める（コマンドからは分からない） |
| 別のマシンへ理由を渡す | `hc exec` に `--env OPREASON_SSH_REASON=pct:…`・`--env OPREASON_SSH_REASON_SOURCE=…` を足す（`hook.json` の forward。値は percent-encoding で、向こうの `op-reason-ssh` と中継が戻す） |

| 置くもの | 中身 |
| --- | --- |
| Claude Code | `~/.claude/settings.json` の `PreToolUse` の matcher `Bash` に、exec form の `{"type": "command", "command": "<profile>/bin/op-reason", "args": ["--hook", "claude"], "timeout": 10}`（`bootstrap-claude-hook.sh`） |
| Codex CLI | `~/.codex/hooks.json` の `PreToolUse` の matcher `Bash` に `<profile>/bin/op-reason --hook codex`（timeout 10。`bootstrap-codex-hooks.sh`）。Codex は hook ごとに中身の hash で信頼を覚えるので、足したとき（と中身を変えたとき）は Codex の `/hooks` で信頼し直す |
| agy | `~/.gemini/config/hooks.json` のキー `dotfiles-op-reason` に、matcher `run_command` の `<profile>/bin/op-reason --hook agy`（timeout 10。`bootstrap-agy-hooks.sh`）。agy は hook をキーの名前の順に流し、止めた呼び出しでは後ろの hook を呼ばない |
| `~/.config/op-reason/hook.json` | `nix/files/op-reason/hook.json`（op-reason を入れるマシンに置く。op-reason は読むだけで書かない）。forward は `hc exec` だけ（hc 0.1.22 の `hc run` は `--env` を受けず、足すと `hc run` が落ちる）。`ssh-commands` は、dotfiles の中の ssh の包みのうち名前が ssh でない `pf`（Windows の PowerShell の関数）。`deny-op` は false（0.13.0 からの、Windows で `op`・`op.exe` の直打ちを止める部分を切る。Windows ではどのホストでも dotfiles の hook `op-guard` が止めるので、二重に止めない。WSL・Linux の `op` は op-reason なので、この欄は効かない） |

- `<profile>/bin/op-reason` は `op-reason.json` の `hook.command`（home-manager の profile の bin）。世代を切り替えても変わらないので、版を
  上げても登録は書き換わらない（Codex の信頼も外れない）。`op-reason.json` の `hook` が on なのに無ければ、setup は登録せずにそう 1 行出す
- hook は承認しない。Claude Code には permissionDecision を付けずに書き換えたコマンドを返すので、権限の規則は頭の `export …;` を含めた
  コマンドに当たる（書き換えで確認が増えるなら、`hook.json` の `"describe": false` で説明を理由にするのをやめる）。`plan`・`dontAsk` の
  モードでは何もしない
- 同じ呼び出しを書き換えるほかの hook と並べない（どのエージェントも、どちらの書き換えが勝つかを決めていない）。dotfiles の hook は書き換えを
  返さない（止める・知らせるだけ）。[ssh-agent-notice](#1password-の-ssh-承認を知らせるフック) は、この hook が止める呼び出しでは黙り、ほかは
  説明を理由として知らせる。[op-reason-guard](#opexe-の直打ちを止め承認の拒否のあとは問いを出させるフック) は `op.exe` の直打ちを止める hook で、役目は重ならない
- 確かめる: SSH の中継を使うマシンで `jq '.hooks.PreToolUse[] | select(.hooks[].args? == ["--hook", "claude"])' ~/.claude/settings.json`。
  Claude Code に「`ssh <host> true` を打って」と頼むと、まず hook に止められ、理由を付けて打ち直したコマンドで中継の窓に理由が出る

#### コマンドの前に理由の窓を出すフック (ask-reason)

ask-reason の hook `ask-reason hook claude|codex|agy`。エージェントが人に何かを求めるコマンド（UAC・ブラウザのサインインなど。ask-reason の
規則に当たるもの）を打つ前に理由の窓を出し、理由が無ければ止める。打った後に窓を閉じる。登録するのは ask-reason を入れるマシン
（`dotfiles.askReason.enable`。`~/.local/state/dotfiles/ask-reason.json` の `hook`）だけで、ほかでは dotfiles が置いたものを外す。Claude Code の
`PreToolUse` は `onFailure: "block"` なので、起きない command を登録すると全部の Bash が止まる。command は世代に属さない入口で、ask-reason が
無ければ何も答えずに 0 で終わる。置くものと決まりは [ask-reason の「hook」](#hook)。

#### ほかの repo への参照で push・PR を止めるフック

`PreToolUse` フック（`nix/files/claude/hooks/xref-guard.sh`）。Claude が public な repo に、ほかの repo の issue・PR・commit への
参照（`owner/repo#番号`・`owner/repo@sha`・github.com の issues・pull・discussions・commit の URL）を書こうとしているとき、
`git push` と `gh pr create` などを打つ前に止め（`permissionDecision` の deny）、どの commit・どの行か・どう直すかを返す。
GitHub は参照先の timeline に「mentioned this」「referenced」の跡を残し、付いた跡は本文を直しても force push で commit を外しても
消えないため（経緯は [ADR 033](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/033_claude_xref_guard_20261024T223152JST/README.md)。決まりは claude-skills の
pjp-dev-tracker の「repo に書くもの」）。判断は script がするので token を使わない。

| コマンド | 見るもの | 数える参照 |
| --- | --- | --- |
| `git push`（`git -C … push` も） | 押す commit（どの remote-tracking ref からも辿れないもの。新しい方から 1000 個。同じコマンドの `--amend` で書き換える HEAD は数えない）と、同じコマンドで push より前に作る commit（`git commit -m`・`-F`）の message | backquote の中も |
| `gh pr create`・`edit`、`gh issue create`・`edit` | タイトル | backquote の中も |
| 同上と `gh pr comment`・`review`、`gh issue comment` | 本文・コメント（`--body`・`--body-file`。`"$(cat <<'EOF' … EOF)"` は heredoc の本文を読む） | code block と inline code の外だけ |
| `gh pr merge` | merge の commit の件名・本文 | backquote の中も |

- 止めるのは public な repo と、公開範囲を確かめられない repo（gh が無い・未ログイン・github.com でない host）だけ。公開範囲は
  参照が見つかったときだけ `gh repo view` で引く（10 秒で切る。控えは持たない）。同じ repo の参照と `#番号`、手元の path への
  push は見ない。repo を渡していない gh の「同じ repo」は、`gh repo set-default` の repo（無ければ dir の remote の repo を全部）
- 同じコマンドの前の方で書いたファイル（`cat <<EOF > body.md`・`tee body.md`）は、後ろの `--body-file`・`git commit -F` で
  書いた中身を読む。`bash <<EOF`・`cat … | bash` に渡した script も読む
- 意図して参照するときは、**ユーザーが明示したときだけ**、コマンドの頭に `PJP_ALLOW_XREF=1` を付けて打つ（`env` の引数・
  `bash -c` の中にも効く。止めたときに返す文にも「自分の判断では付けない」と書いてある）
- コマンドの文字の読み方は[前述](#1password-の-ssh-承認を知らせるフック)の hook と同じく近似で、script の中・関数・alias・
  変数に入れたコマンド、`gh api` で書くコメント、`gh pr create --fill` は見えない。64 KB（gawk・mawk の無いマシンでは 16 KB）を
  超えるコマンドは中を読まず、参照か `git … push` があれば止めて、本文をファイルにするかコマンドを分けるよう返す
- ユーザーが手で打つ push・PR は止めない（git の pre-push hook は使わない）
- 入口 `bash-hooks.sh` が `PreToolUse` で流す（[フックの登録](#フックの登録冪等更新時も毎回走る)）

#### public な repo へ出す前に業務や private の語を確かめるフック

`PreToolUse` フック（`nix/files/claude/hooks/public-vocab-guard.sh`。public 語彙の関門）。Claude が public な repo へ commit・PR や
issue の文・release・`gh api` の書き込みを出そうとしたら、打つ前に 2 段で確かめ、確かめていないものを止める（`permissionDecision`
の deny）。public な repo に一度出した語と画像は、force push で branch から外しても、古い commit は SHA で、本文の古い版は編集の
履歴で引けて消しきれないため（設計は dotfiles-private の `docs/superpowers/specs/2026-12-12-public-vocab-gate-design.md`。2 段目を
既定で流すわけは `docs/adr/192_public_vocab_check_by_default_20261226T204602JST/README.md`）。

| 段 | 何をするか | いつ | 通す口 |
| --- | --- | --- | --- |
| 1 段目 | private な禁止語の一覧と、文字のまま突き合わせる（AI を使わない） | 毎回 | `PJP_PUBLIC_VOCAB=allow` |
| 2 段目 | 出すものに「確かめた」印があるかを見る。印は skill `pjp-public-vocab-check` が、subagent に差分・commit の message・画像・本文を読ませてから付ける | 毎回。印が無ければ止め、聞かずに検査を流して印を付け、打ち直すよう返す | `PJP_PUBLIC_VOCAB=skip`（1 段目は流す） |

ユーザー（指揮役から任された子の会話なら指揮役）に聞かせるのは、1 段目に当たった語をそのまま出したいとき（子の会話では、語を替える
前にも）・2 段目で怪しい語や画像が見つかったとき（読み切れないものも）・印を付けられない操作（下の表の「いつも聞く」）のときだけ。
通す口は、ユーザーがそう言ったときだけ付けさせる。検査しても通らないもの（glob で書いた asset の名前・読めない印のファイル）には、検査の
前にそこを直すよう返し、公開範囲を引けない行き先は public とみて検査させる。

| コマンド | 出すもの |
| --- | --- |
| `git push`（`git -C … push`・`git gh push` も） | 押す commit（押す ref から辿れて、押す先の remote の追跡 ref からも、public と分かったほかの remote（fork の upstream など）の追跡 ref からも辿れないもの。押す ref の決め方は[前述](#ほかの-repo-への参照で-pushpr-を止めるフック)の hook と同じで、refspec の `:`・`push.default=matching` は branch を全部、push の URL が複数ならどれも見る。1000 個まで） |
| `gh pr create`（`new`）・`edit`・`comment`・`review`・`merge`・`close`・`reopen`、`gh issue create`（`new`）・`edit`・`comment`・`close`・`reopen` | タイトル・本文・コメント（`--body-file`・heredoc・`$(cat …)` も読む）・merge の件名と本文 |
| `gh release create`・`edit`・`upload` | タイトル・notes・asset のファイル（と、その名前を 1 段目で） |
| `gh api`（REST）の `POST`・`PUT`・`PATCH` で `repos/<owner>/<repo>/…` へ書くもの | `-f`・`-F` の値（`@file` はファイル）・`--input` のファイル。`repos/<owner>/<repo>` を `visibility=public`・`private=false` にする書き込み（いつも聞く）と、`user/repos`・`orgs/<org>/repos` に `private` を渡さずに repo を作る書き込みも |
| `gh repo create --public`（`--public=true` も）、`gh repo edit --visibility public`・`-d` | 説明と `--push` の commit。public にする操作と `--template` は印を付けられないので、いつも聞く |
| `glab mr create`（`new`）・`update`・`note`・`comment`・`merge`、`glab issue create`（`new`）・`update`・`note`・`comment` | タイトル・説明・コメント（`-m` の無い note は stdin）・merge の message・`--attach` のファイル（`glab mr create --push` は押す commit） |

- 同じコマンドの前の方に、読むだけと分かっているコマンド（`git status`・`fetch`・`add`・`push`、`ls`・`grep`・`jq` など）のほかが
  あれば（`git commit`・`switch`・`reset`・`branch -f`・`branch -u`・`remote add`・`remote set-url`・`config` の書き込み・`fetch` の
  `<src>:<dst>`、`sed -i`・`cp`・build の script など）、後ろの push の押す commit と、gh・glab の読む本文や asset のファイルは hook の
  時点では決まっていないので止め、`PJP_PUBLIC_VOCAB=allow` でだけ通す（`skip` では通さない）。分けて打つよう返す。remote の名前（同じ
  コマンドで足すまだ無い名前も）への push は、押す先が決まらないものとして止める。heredoc・`echo … >`・`tee` で書いた本文は、書いた
  中身を読む

- 公開範囲: github.com は `gh repo view` で引き（10 秒で切る。控えは持たない）、GitLab（host の名前に `gitlab` を含む）は資格情報を
  付けない `curl https://<host>/api/v4/projects/<path を URL encode>` で、200 なら public、401・404 なら public でない
  （internal・private は名前を出さずに 404 を返す。403 は前に置いた CDN などが断ることがあるので、引けないものとして止める。glab は
  要らない）。ssh の形の URL の別名は `ssh -G` で解く（`github.com`・`ssh.github.com`・`gitlab.com` のほか）。private・internal と、
  ほかの host（CodeCommit・社内の Gitea など）は通す。public と、引けない（gh・curl が無い・未ログイン・時間切れ）ものは止める。
  出すものの無いコマンドと、削除・`--dry-run`・手元の path への push は公開範囲も引かない
- 禁止語の一覧: `PJP_PUBLIC_VOCAB_DENY`（ファイルのパス）→ `$DOTFILES_PRIVATE_DIR/public-vocab/deny.txt` → `$(ghq root)/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt`
  → `~/ghq/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt` の最初にあるもの。1 行 1 語で、頭の BOM・前後の空白と、空行・
  `#` の行は飛ばす。語は文字のまま（ASCII の大文字小文字は区別しない。英数字で終わる語は、長い語の一部には当てない）。commit の message・
  差分の足した行・足したファイルの名前・文を見て、当たったら場所と一覧の何行目かだけを返す（語そのものは会話に出さない）。一覧が
  無いマシンでは 1 段目を飛ばし、止めるときの文で知らせる
- 印: `${XDG_STATE_HOME:-~/.local/state}/pjp-public-vocab/marks`（repo の外なので push されない）。commit は SHA、文は末尾の
  改行・空白と CRLF を除いた中身の SHA-256、ファイルはバイトのままの SHA-256 で持つ。rebase で SHA が変わった commit は確かめ直し
  になるので、不要な細かい push は避け、commit は手元に積んで PR を出すとき（と CI やレビューの直しを出すとき）にまとめて push する
  （重いテストの全体は、CI で同じものが走るなら手元で流さず CI に任せ、語彙・秘密の確かめは各 push の前に毎回手元で行う。共通の指示の
  「重いテストは CI に任せる」と「public な repo へ出す」）
- 同じ script が skill の呼ぶ CLI も兼ねる（`bash ~/.claude/hooks/public-vocab-guard.sh check|mark [--dir <repo>] [--text <文>]…
  [--text-file <f>]… [--file <f>]… [<rev>…]`。rev を渡さなければ、今の branch の push 先の remote の追跡 ref から辿れない commit）。
  hook から切り離して、private な repo で積んだ commit を public へ写す前（merge の前）にも呼べる
- 見えないもの: script の中・関数・alias に入れたコマンド（script を流すと、同じコマンドの後ろの push などは止める）、`gh api graphql`
  の mutation、`glab api`・`glab release`、`git subtree push`、annotated tag の message、ブラウザで上げる画像。引数の文の中の `$( )`
  （`cat` のほか）・値の分からない変数・`$'…'` の `\n`・`\t` のほかの escape は解けず、字のまま 1 段目にかける（`skip` のときは 1 段目
  しか残らないので、本文はファイルにして `--body-file` で渡す）。ユーザーが手で打つ push・PR は止めない
- 入口 `bash-hooks.sh` が `PreToolUse` で流す（[フックの登録](#フックの登録冪等更新時も毎回走る)）。Linux の agy・Codex でも、
  シェルの道具の PreToolUse で同じ入口が流す（[Antigravity の設定と導入](#antigravity-agy-の設定と導入)・[Codex CLI の設定と導入](#codex-cli-の設定と導入)）

#### 設計の文書を public な repo の docs/ に書かせないフック

`PreToolUse` フック（`nix/files/claude/hooks/docs-guard.sh`）。この repo は public なので、設計の文書（spec・実装計画・ADR・
textbook・図）は private な dotfiles-private の `docs/` に置く（決まりは repo の直下の [`CLAUDE.md`](../CLAUDE.md)、経緯は
dotfiles-private の [ADR 035](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/035_dotfiles_docs_private_20261025T150115JST/README.md)）。
Claude が `Write`・`Edit`・`MultiEdit`・`NotebookEdit` でこの repo（worktree も）の直下の `docs/` に書こうとしたら止め
（`permissionDecision` の deny）、書き先（dotfiles-private の `docs/` の同じ相対パス）と取り方を返す。

- 止める repo は hook の中の表で決める（今は `pollenjp/dotfiles` → `pollenjp/dotfiles-private` の 1 行）。origin の URL の
  `owner/repo` で当てるので、worktree でも効く。公開範囲は gh で引かない（表に無い public な repo の `docs/` は
  止めない）。ほかの repo にも効かせるなら、表に足す
- 下の階層の `docs/`（`nix/pkgs/<道具>/docs/` など）は止めない
- Bash で書くもの（`cat > docs/…`）は見ない。抜けたものは CI の `lint` ジョブの「docs/ を置かない」が落とす
- 通す口は無い。public に置く文書が要るようになったら、表と CI の step を直す
- 登録は上と同じ `./nix/scripts/bootstrap-claude-hook.sh` が `hooks.PreToolUse` に 1 件（`Write|Edit|MultiEdit|NotebookEdit`）足す

#### PR に gh の認証ユーザーを assignee で付けさせるフック

Claude が PR を作るたびに、既定では gh で認証しているユーザー（`@me`。アカウントは gh の認証で決まる）を Assignees に付ける。
別アカウントの `gh` 認証を使うマシン等では、ホスト設定 `dotfiles.agents.prAssignee`（`mkHome` の `agents.prAssignee` または `modules` の
`dotfiles.agents.prAssignee`）で既定 Assignee を上書きできる（`"@me"` または GitHub ユーザー名形式 `^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$`。
未設定 `null` のときは `@me`）。決まりと付け方・確かめ方の正本は、public な agent-skills の skill `pjp-gh-pr-create`（setup の `bootstrap-agent-skills` が配る。
[公開の skill 置き場 (agent-skills)](#公開の-skill-置き場-agent-skills)）で、環境変数 `PJP_PR_ASSIGNEE` が設定されていればその値を、未設定なら `@me` を使って
`gh pr create --assignee` を付け、`gh pr view` で付いたかを確かめさせる（経緯は dotfiles-private の
[ADR 039](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/039_claude_pr_assignee_20261030T172236JST/README.md)）。

- `dotfiles.agents.prAssignee` の値は `~/.local/state/dotfiles/pr-assignee.json`（未設定時 `{"assignee":null}`、設定時 `{"assignee":"alice"}`）に書き出す
- 設定時のみ（`null` のときは出さない）、各エージェントの環境変数（Claude Code は `settings.json` の `env`、`agy-git`、`codex-git`、`herdr-core` の wrapper と `HC_LOGIN_CAPTURE` の login 初期化）へ `PJP_PR_ASSIGNEE=<値>` を渡す

skill が読まれなかったときの念押しが `PostToolUse`・`PostToolUseFailure` フック（`nix/files/claude/hooks/pr-assignee-nudge.sh`）。
期待する Assignee は `PJP_PR_ASSIGNEE` → `~/.local/state/dotfiles/pr-assignee.json` の `.assignee` → 既定 `@me` の順で解決し、
`gh pr create` の後に文脈へ 1 文を差し込む。PR はもう出来ているので止めない。

| 知らせる場面 | 条件 | 差し込む文の要旨 |
| --- | --- | --- |
| 指定なし | `gh pr create` が PR を作った（出力に PR の URL がある）のに、assignee の指定（`--assignee`・`-a`。`--assignee=…`・`-a=…`・`-da` のように束ねたものも）が無い | `gh pr edit <URL> --add-assignee <期待値>` で付け、`gh pr view` で確かめる |
| `@me` のみ指定 | 期待値が `@me` 以外のときに、`gh pr create` が `--assignee @me`（`-a @me`・`--assignee=@me`・`-da @me` 等）だけを指定して作った | このホストの既定 Assignee を示し、意図した指定でなければ `gh pr edit <URL> --add-assignee <期待値>` で追加し `gh pr view` で確かめる |
| 作ったあとで落ちた | 出力に gh の `pull request update failed` がある（PR は出来ていて、assignee などを付ける段で落ちた） | 作り直さず、`gh pr view` で確かめ、空なら `gh pr edit <URL> --add-assignee <期待値>` で付ける（指定があっても知らせる） |

- 既存の PR を返しただけ（`a pull request for branch … already exists`）・PR の URL が無い（`--web` など）では黙る。subagent の
  中でも知らせる（subagent も PR を出す）
- `gh pr create`（`gh pr new`）を打ったコマンドのときだけ見る。コマンドの頭か `;`・`&`・`|`・`(`・`` ` ``・改行の後ろに（`VAR=値`・`env`・
  `bash -lc`・`pwsh -Command` を挟んでよい）あるかを 1 つの正規表現で見るので、`git grep 'gh pr create'` の出力に PR の URL や `pull request update failed` が
  あっても黙る（登録の `if` は、`$VAR` や `$( )` のあるコマンドでは字が合わなくても hook を起こし、Codex CLI と Antigravity の登録には無い）
- 指定は近似で読む。heredoc の本文と引用符の中を外し、`;`・`&`・`|`・改行で分けて、`gh pr create` の後ろの語を見る（本文や
  タイトルに `--assignee` と書いても指定と数えない）。引用符の中にだけ `gh pr create` があるとき（`bash -c '…'`）は、引用符の
  中を読み直す
- 付けたくないマシンでは、user の `settings.json` の `skillOverrides` で `pjp-gh-pr-create` を `off` か `user-invocable-only` に
  する（skill が呼べなくなり、hook も黙る。dotfiles はこの key を書かない）
- 登録は上と同じ `./nix/scripts/bootstrap-claude-hook.sh` が `hooks` の `PostToolUse`・`PostToolUseFailure` に 1 件ずつ（`Bash` +
  `if: "Bash(gh pr create *)"`）足す。`gh pr create` の後ろにつないだコマンドが落ちると、Bash は PostToolUseFailure にだけ来る
- [Antigravity](#antigravity-agy-の設定と導入)・[Codex CLI](#codex-cli-の設定と導入) でも、入口が入力を直して同じ script を流す（各節の念押しの表）

#### op.exe の直打ちを止め、承認の拒否のあとは問いを出させるフック

`nix/files/claude/hooks/op-reason-guard.sh`。WSL の `op`（[前述](#wsl-の-op-を理由つきで呼ぶ-1password-cli)）を Claude の作業に使わせる。
どのマシンにも置き、`op` の無いマシン（`~/.local/state/dotfiles/op-reason.json` の `enable` が false。
`home/modules/op-reason.nix` が書く）では黙る。

| いつ | すること |
| --- | --- |
| 打つ前（PreToolUse） | `op.exe` を直に起こすコマンドを止め（deny）、`op --reason "<なぜ op を呼ぶか>" …` で打ち直すよう返す（初めてなら `op-reason --skill` を読むよう添える）。承認は呼び出しごとに出るので、呼ぶ回数を減らす書き方（`vault get` を 11 回打たず `vault list --format json` を 1 回にするなど）と、op を打つ Bash の timeout を長く（600000）することも促す。承認の要らない `whoami`・`signout`・`--version`・`--help` は止めない |
| 拒否・時間切れ・止められたあと（PostToolUse・PostToolUseFailure） | op-reason の記録（`~/.local/state/op-reason/log.jsonl`）に、この会話（`session_id`）の承認の拒否・時間切れ・承認を待つ間に止められた（end の `interrupted`）・ほかの op の承認待ちが終わらない（refused の `lock-timeout` と、Windows の mutex を待ち切れなかった end の `lock-timeout`）・それを待つ間に止められた（refused の `interrupted`）があれば、Claude に「同じ op を打ち直さない。何を・なぜ・どこからを書いてから、① 直し方（許可する・Bash の timeout を長くするなど）で 1 回だけ打ち直す（推奨）② 飛ばして進める ③ 止める の問いを出す」と足す。続けて承認の画面が出ると、慣れで許可しやすくなるため。読むのはこの会話の記録だけなので、どこからは「この会話」と書かせる（記録の `caller` は読まない）。hc の指揮役の子（hc の端末の親か label `pjp.role=child`。ssh-agent-notice.sh と同じ見分け方）は AskUserQuestion を使わずに問いを書いて終え、subagent は報告に書く |
| Windows の部品が無いと断られたあと（同上） | refused の `no-exe`・`no-launcher`（op-reason の `op-reason.exe`・`launcher.ps1` が見つからない）なら、入れるまで打ち直しても同じく断られるので、① Windows に op-reason の zip を入れてもらってから（Windows の `dotfiles apply` か PowerShell で `Install-OpReason`）1 回だけ打ち直す（推奨）② 飛ばす ③ 止める の問いを出させる。`no-powershell`（launcher に固定したときに `powershell.exe` が見つからない）なら、① は WSL の PATH の `powershell.exe`（か `OPREASON_POWERSHELL`）を確かめてもらってから打ち直す |

- コマンドの読み方は ssh-agent-notice.sh と同じ（引用符・heredoc の本文・コメントの中の `op.exe` では止めない。包むコマンドを外し、
  `bash -c` などに文字列で渡したものは読み直す）。それに `powershell`・`pwsh` の `-Command`・`-c` と `cmd` の `/c` の中も読み、
  `C:\…\op.exe` のような `\` のパスも見る。script の中・関数・変数に入れた `op.exe` は見えない
- 拒否・時間切れは op の stderr の文言ではなく、op-reason の記録（`end` の `result`）で見る（op-reason は op の stderr を変えない）。
  `op-reason.exe` が動かず `launcher.ps1` に回った呼び出し（end の `fallback`）なら、問いの文にそれを添える（Smart App Control に
  止められたかの手がかり）。記録の形と断りの理由は op-reason の `docs/architecture/README.md`
- 入口 `bash-hooks.sh` が `PreToolUse`・`PostToolUse`・`PostToolUseFailure` で流す（[フックの登録](#フックの登録冪等更新時も毎回走る)）

#### gist やペースト共有のサービスへ上げさせないフック

`PreToolUse` フック（`nix/files/claude/hooks/gist-guard.sh`）。Claude が gist やペースト共有のサービス（0x0.st・transfer.sh・
termbin など）へ上げるコマンドと、gist を作る・書き換える MCP の tool を、打つ前に**いつも**止め（`permissionDecision` の deny）、
わけとどうするかを返す。確かめずに外へ上げると private な中身も公開され、secret gist も URL を知る人には読めるため（経緯は
dotfiles-private の [ADR 047](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/047_claude_gist_guard_20261109T222451JST/README.md)）。
判断は script がするので token を使わない。

| 止めるもの | 止めないもの |
| --- | --- |
| `gh gist create`・`new`・`edit`・`rename` と知らない subcommand（`hub gist create`、GitLab の `glab snippet create` も） | `gh gist list`・`view`・`clone`・`delete`、`--help` |
| `gh api`・`curl`・`wget`・HTTPie での gists の API への書き込み（POST・PATCH・PUT。GHES の `/api/v3/gists` も） | GET・HEAD・DELETE |
| push の先（pushurl と insteadOf を解いた URL。同じコマンドの `git remote add`・`set-url` も）が gist の `git push` | gist でない repo への push、gist の clone・fetch、`--dry-run` |
| ペースト共有のサービスへの送信（curl の `-d`・`-F`・`-T`、wget の `--post-file`、nc・socat・telnet の宛先、`> /dev/tcp/…`）と専用のコマンド（`pastebinit`・`wgetpaste`・`fpaste`・`gist`・`haste` など） | そのサービスからのダウンロード、専用のコマンドの `--help` |
| python・node などの `-c`・`-e`・stdin・同じコマンドで書いた script にある、gist の API・ペースト共有のサービスの URL と `create_gist` など | URL の path にサービスの名前があるだけのもの（`https://example.com/0x0.st`） |
| MCP の tool のうち、名前に gist と書き込みの語を含むもの（GitHub の MCP の `create_gist`・`update_gist`） | `get_gist`・`list_gists`・`delete_gist` |

- 通す口は無い（xref-guard の `PJP_ALLOW_XREF=1` のような印は作らない。Claude が自分で付けられてしまうため）。上げたいときは、
  ユーザーが自分で `! gh gist create <file>` のように `!` を付けて打つ。`!` で打つコマンドには PreToolUse の hook が走らない
  （Claude Code 2.1.319 で確かめた）。止めたときに返す文は、回り込まない（別のコマンド・別のサービス・script のファイルに書いて
  流す、をしない）こと・ユーザーに `!` で打ってもらうこと・Notion に載せたい HTML は Notion の HTML ブロック（`.html` を File
  Upload で上げ、`embed.file_upload` に付ける）で直接載せることを Claude に伝える
- ペースト共有のサービスは、host が hook の中の一覧（`paste_hosts`。0x0.st・transfer.sh・temp.sh・catbox.moe・pastebin.com・
  paste.rs・dpaste・sprunge.us・termbin.com・rentry など 26）の domain かその sub-domain なら止める。増やすときは一覧に足す
- コマンドの読み方は xref-guard と同じ lexer（`/dev/tcp/…` への書き込みを拾うよう足した）で、包むコマンド・`bash -c`・`eval`・
  `ssh <host> <コマンド>`・`find -exec` の中と、同じコマンドで書いた script（`bash up.sh`・`source`）も読む。commit の message・
  grep の引数・heredoc の本文に書いただけでは止めない。script のファイルの中（同じコマンドで書いたものを除く）・関数・alias・
  組み立てた URL・短縮 URL・一覧に無いサービスは見えない（手癖を止めるためのもので、回り込みを全部は塞げない）。64 KB（gawk・
  mawk の無いマシンでは 16 KB）を超えるコマンドは中を読まず、上げる形の文字があれば止めてコマンドを分けるよう返す
- `Bash` は入口 `bash-hooks.sh` が `PreToolUse` で流し（[フックの登録](#フックの登録冪等更新時も毎回走る)）、MCP の tool（`mcp__.*[Gg]ist.*`）はこの script を直に登録する。
  MCP の tool の名前は `mcp__<server>__<tool>` なので、gist を名前に含む tool でだけ hook が走る

#### venv の外への install と IaC の実物を変える操作を止めるフック

`PreToolUse` フック（`nix/files/claude/hooks/install-iac-guard.sh`）。Claude が venv・project の外（system・user の環境）へ入れる
install と、terraform・tofu・terragrunt で実物（資源か state）を変える操作を打つ前に止め（`permissionDecision` の deny）、代わりの
手を返す。install は `~/.claude/CLAUDE.md` の「同梱 script の依存ツール」の 4 つ（`pip install`・`npm install -g`・`apt install`・
`brew install`）の意味、IaC は「実環境への apply は merge の後に人が流す（Claude は検査か plan まで）」の線で止める（設計は
claude-skills の `docs/superpowers/specs/2026-11-13-lang-prefs-pack-design.md` の §3.5、dotfiles の分で決めたことは
dotfiles-private の `docs/superpowers/plans/2026-11-13-lang-prefs-pack-dotfiles.md`）。判断は script がするので token を使わない。

| 止めるもの | 止めないもの |
| --- | --- |
| `pip`・`pip3`・`python -m pip`・`python3 -m pip` の `install` で venv の印が無いもの。`sudo` 付き・`--user`・`--break-system-packages` はいつも。パスで呼ぶ interpreter はパスで決める（activate の後の `/usr/bin/python3 -m pip` も止める） | venv の印のある pip（venv の中のパスの interpreter（root に `pyvenv.cfg` がある・名前が venv や env・同じコマンドで作った venv）、素の名前なら同じコマンドの先の `source …/bin/activate`・`uv run`・`poetry run` などの後ろ・hook の env の `VIRTUAL_ENV`）、`-t`・`--target`、`--dry-run`、`--help` |
| `uv pip install --system`（`--break-system-packages`・頭の `UV_SYSTEM_PYTHON=1`・`--python <venv でないパス>` も） | `--system` の無い `uv pip install` |
| `npm install -g`（`npm i -g`・`--global`・`npm -g install` も）・`pnpm add -g`・`yarn global add`・`bun add -g` | `-g` の無い `npm install`・`pnpm add`、`pipx install`・`cargo install`・`uv tool install`・`go install` |
| `apt install`・`apt-get install`・`brew install`（`sudo` 付きも。`sudo DEBIAN_FRONTEND=noninteractive apt-get install` のように `sudo` の後ろに代入を置いたものも） | `apt list` などの読むだけのもの、確かめるだけの形（`apt-get install -s`・`--simulate`、`brew install --dry-run`、`npm install -g --dry-run`） |
| `terraform`・`tofu` の `apply`・`destroy`・`import`・`taint`・`untaint`・`force-unlock`・`refresh`、`state rm`・`mv`・`push`・`replace-provider`、`workspace delete`、`-migrate-state`・`-force-copy` 付きの `init` | `plan`・`validate`・`fmt`・flag の無い `init`・`output`・`show`・`state list`・`show`・`pull`・`graph`・`providers`・`test`・`workspace select`、`state rm`・`mv` の `-dry-run`、`-help` |
| `terragrunt` の同じ操作（`run --all apply`・`run -- apply`・`stack run apply`・`run-all destroy` のように別の語の後ろに来る形も）と `apply-all`・`destroy-all`・`backend bootstrap`・`delete`・`migrate` | 包み（`make apply`・`mise run apply`・repo の script の `apply`）、`git apply`・`kubectl apply` |

- コマンドの読み方は xref-guard と同じ lexer（写しが同じかは `nix/tests/hook-lexer-copy.test.sh` が確かめる）で、commit の
  message・`echo`・heredoc の本文・引用符の中に書いただけでは止めない。包むコマンド（`env`・`sudo`・`timeout`・`nix develop -c`・
  `mise exec --` など）とその後ろの代入・`bash -c`・`eval`・`cat <<EOF | bash`・`echo … | bash` の中も読む。64 KB（gawk・mawk の
  無いマシンでは 16 KB）を超えるコマンドは中を読まず、行を `;`・`&`・`|`・`(`・`)` で分けた頭に止める形があれば止めて、
  コマンドを短くするよう返す（awk で 1 回読むだけなので、区切りの多い長い 1 行でも 1 秒ほどで終わる）
- 通す口は、ユーザーがこの会話で明示したときだけ付けるコマンドの頭の `PJP_ALLOW_INSTALL=1`（install）・`PJP_ALLOW_IAC=1`（IaC）。
  片方を付けても、もう片方は通さない（止めたときに返す文にも「自分の判断では付けない」と書いてある）
- IaC の分は host の option `dotfiles.agents.iacGuard.enable`（既定 `true`。旧 `dotfiles.claude.iacGuard.enable` も後方互換エイリアスあり）で外せる。外すのは、agent が sandbox で自分で
  プロジェクトを作って消すマシンだけ（止めると agent が進めない）。値は `~/.local/state/dotfiles/iac-guard.json`
  （`{"enable": <bool>}`）に落ち、hook が読む（無い・壊れているときは止める）。反映は `home-manager switch`。外しても install は止める
- 入口 `bash-hooks.sh` が `PreToolUse` で流す（[フックの登録](#フックの登録冪等更新時も毎回走る)）

#### 作り始め・依存を足すコマンドで読む skill を知らせるフック

`PreToolUse` フック（`nix/files/claude/hooks/lang-nudge.sh`）。project を作り始めるコマンドと依存を足すコマンドを打つときに、読む
skill を Claude の文脈へ 1 文で差し込む（`additionalContext`）。止めない。言語・道具ごとの好みと tips の正本は claude-skills の pack
`lang` の skill（一覧では名前だけ）と、依存を足す前に読む `pjp-dep-release-age` で、hook はその瞬間を知らせるだけ（設計は
claude-skills の `docs/superpowers/specs/2026-11-13-lang-prefs-pack-design.md` の §3.6）。

| コマンド | 差し込む文の要旨 |
| --- | --- |
| `cargo new`・`cargo init` / `uv init` / `go mod init` / `npm init`・`pnpm init`・`npm create`・`pnpm create` / `ansible-galaxy init`（`role init`・`collection init` も） | Rust / Python / Go / Node.js / Ansible の作業は、Skill tool で `pjp-rust` / `pjp-python` / `pjp-go` / `pjp-node` / `pjp-ansible` を名前を指して呼んでから進める |
| `cargo add`・`uv add`・`pnpm add`・引数のある `npm install`（`npm i`・`npm add` も）・`go get`・`yarn add`・`bun add` | 依存を足す前に `pjp-dep-release-age` を読む |

- 名指しする skill が無いマシン（claude-skills を取れない）と、user の `settings.json` の `skillOverrides` でその skill を `off`・
  `user-invocable-only` にしたマシンでは、その skill の文を出さない（`name-only` は名前で呼べるので出す）
- コマンドは pr-assignee-nudge と同じく近似で読む（heredoc の本文と引用符の中を外し、単純コマンドの頭の代入と包み（`nix develop -c`・
  `mise exec --` も）を外した語を見る）。`bash -c '…'` の中と、オプションの値を前に置いたもの（`npm --prefix <dir> install …`）は
  読み落とす。32 KB を超える入力は読まない（作り始め・依存を足すコマンドは短く、jq の正規表現が長いコマンドで遅くなるため）
- PreToolUse の `additionalContext` は tool の結果と一緒に Claude に届くので、PostToolUse と同じ時に読まれ、コマンドの成否によらない
- 入口 `bash-hooks.sh` が `PreToolUse` で流す（[フックの登録](#フックの登録冪等更新時も毎回走る)）
- [Codex CLI](#codex-cli-の設定と導入) には PreToolUse に、[Antigravity](#antigravity-agy-の設定と導入) には PostToolUse に置く（agy の PreToolUse には文脈に文を差し込む口が無いので、
  agy ではコマンドを打った後の知らせになる）。どちらも文から Claude Code 固有の言い方（`Skill tool`・`CLAUDE.md`・`.claude/rules`）を外す

#### 素の ntn と ntn の認証の失敗で Notion の認証の決まりを知らせるフック

`PreToolUse`・`PostToolUse`・`PostToolUseFailure` フック（`nix/files/claude/hooks/ntn-auth-nudge.sh`）。Notion の CLI の `ntn` を素で
打とうとしたときと、tool の出力に ntn の認証の失敗が出たときに、skill `pjp-notion-profile`（private な agent-skills-private のもの）の
節「ntn login を頼む前に」を読むよう、Claude の文脈へ 1 文で差し込む（`additionalContext`）。止めない。`pjp notion-profile ntn …`・
`pjp notion-profile exec -- …` で包むと、このマシンに Notion の API キー（`PJP_NOTION_TOKEN_<名前>`）があれば API キー、無ければ ntn login
で動くが、素の `ntn` は ntn login だけを見る。API キーのあるマシンで素の `ntn`（や、中で素の `ntn` を呼ぶ道具）が「ntn login していない」で
落ち、要らない ntn login をユーザーに頼むのを防ぐ。決まりの正本は skill の側で、hook はその瞬間を知らせるだけ。

| 場面 | 差し込む文の要旨 |
| --- | --- |
| 打つ前（`PreToolUse`）: コマンドの語として素の `ntn` がある（`ntn whoami`・版と help・引数なしの `ntn` は数えない） | 素の `ntn` を打とうとしている。skill の節を読んでから、`pjp notion-profile ntn …` か `pjp notion-profile exec -- …` で打つ |
| 打った後（`PostToolUse`・`PostToolUseFailure`）: 出力に `Failed to create keychain entry`・`No auth token (found) for the current workspace` がある（コマンドは問わない。中で ntn を呼ぶ道具の失敗も） | ユーザーに ntn login を頼む前に、skill の節を読む |

- 同じ会話では、打つ前と打った後の文をそれぞれ 1 回だけ出す（`${XDG_STATE_HOME:-~/.local/state}/pjp-ntn-auth-nudge/<pre|post>-<session_id>`
  の印。7 日より古い印は、印を置くときに消す）
- skill `pjp-notion-profile` が無いマシンと、user の `settings.json` の `skillOverrides` でその skill を `off`・`user-invocable-only` に
  したマシンでは黙る
- コマンドは lang-nudge と同じ近似で読む（heredoc の本文と引用符の中を外し、単純コマンドの頭の代入と包みを外した語の頭が `ntn` か）。
  `pjp notion-profile ntn`・`exec` で包んだもの（頭の語が `pjp`）・`command -v ntn`・commit の message に書いただけのものでは知らせない。
  `bash -c '…'` の中は読み落とす。32 KB を超える入力は読まない
- 入口 `bash-hooks.sh` が `PreToolUse`・`PostToolUse`・`PostToolUseFailure` で流す（[フックの登録](#フックの登録冪等更新時も毎回走る)）
- Linux の Antigravity・Codex CLI でも、入口が入力を直して流す（agy は PostToolUse の `run_command` で、打つ前の知らせ（コマンドを打った後に届く）と
  出力を読むものの 2 回、Codex は PreToolUse と PostToolUse のシェル）。そのときは `CLAUDE_CONFIG_DIR` がその
  エージェントの設定の dir（skill の有る無しをそこで見る）になり、`PJP_HOOK_AGENT` で文から Skill tool の言い方を外す
  （[Antigravity の設定と導入](#antigravity-agy-の設定と導入)・[Codex CLI の設定と導入](#codex-cli-の設定と導入)）
- Windows の Claude Code には、runner が Rust に写したもの（`win/runner/src/hooks/ntn_auth_nudge.rs`）を入れる（`win/README.md` の
  「Claude Code の設定」の hook の表）

#### footer から溢れるリンクを cc-pages の会話のトップページに残すフック

`Stop` フック（`nix/files/claude/hooks/footer-links-archive.sh` と、本体の `footer-links-archive.mjs`）。会話に出たリンクを、footer の
バッジと同じ規則で全部拾って cc-pages の会話のトップページに残す。何を拾い、どこに残し、いつ黙るかは
[溢れたリンクを会話のトップページに残す](#溢れたリンクを会話のトップページに残す)。登録は上と同じ
`./nix/scripts/bootstrap-claude-hook.sh` が `hooks.Stop` に 1 件（matcher なし・`async: true`）足す。

#### `~/h` ハブ向けの子完了通知監視フック (`child-watch`)

`./nix/scripts/bootstrap-claude-hook.sh` が `hooks.Stop` に exec form の `pjp hub child-watch stop --agent claude`（matcher なし・timeout 10）を
1 件登録する（dotfiles-private の ADR 189）。`HC_TERMINAL_ID` 未設定の非 herdr 会話ではファイル I/O・サブプロセス起動なしで即 0 終了（空 stdout）し、
`~/h` ハブで未片付けの `live` な子がいるときだけハブ端末ごとに 1 本の切り離し裏監視 (`pjp hub child-watch watch`) を起こしてリモート子の完了・停止遷移を
順向き `hc get` で検知し、ハブの idle 後にローカル `hc send` で起こす。同じ仕組みを Antigravity (`bootstrap-agy-hooks.sh` の `dotfiles-child-watch`)・
Codex CLI (`bootstrap-codex-hooks.sh` の `hooks.Stop`) にもグローバル登録している。

### statusLine

Claude Code の下端に出る 1 行（`nix/files/claude/statusline-command.sh`）。

```
📄top · <model> · <dir basename> · <git branch>[*] · <context% left>
```

shell prompt（starship）が既に出しているもの（時刻・`user@host`・フルパス）は
意図的に繰り返さない。数百 ms ごとに呼ばれるので `jq` は 1 回にまとめて起動している。

先頭の `📄top` は、cc-pages の会話のトップページへのリンク（OSC 8）。押すと `http://localhost:<port>/s/<session_id>/` が開き、
cc-pages がその会話のトップページ（`/p/<会話>/`）へ送る。footer から溢れたリンクも、そのページの「リンク」の節に残っている
（[溢れたリンクを会話のトップページに残す](#溢れたリンクを会話のトップページに残す)）。狭い pane でも切れないよう先頭に置く。

- 出すのは、入力の `session_id` が英数字と `-` だけで、`cc-pages` が PATH にあり、`CC_PAGES_DISABLE` が空のときだけ（cc-pages の
  無いマシンには出ない。フックと同じ見方）
- `<port>` は `dotfiles.ccPages.port`（`null` なら 7777）。script には `@ccPagesPort@` と書き、home-manager が footer の cc-page の
  規則と同じ port で埋めて置く（`home/modules/claude.nix`）。port を変えたら switch で変わる
- 色は付けず、下線（`ESC[4m`）だけにする。Claude Code は status line の 1 行を dimColor（テーマの inactive 色）で包んで描き、
  footer のバッジ（チケット・PR）も dimColor に下線で描くので、テーマによらずバッジと同じ見え方になる（2.1.322 の本体の JS で
  確かめた）。dim（`ESC[2m`）を足すとバッジより暗く（ほかの欄の dim と同じく、inactive 色にさらに薄さが重なる）、色を足すと
  テーマで見え方が変わる
- 押して開けるのは、Claude Code が status line の OSC 8 をそのまま出す端末
- 問いの上に footer の 2 行を出す mod（claude-skills の `pjp-question-footer`）は status line の 1 行目を写すが、OSC 8 を捨てるので、
  そこの `📄top` は押せない文字になる。また、その 1 行を dimColor で包まないので、そこの `📄top` は既定の前景色に下線で、
  バッジより明るく出る
- 出し方は `nix/tests/statusline-command.test.sh`、port を埋めることは `nix/tests/claude-statusline.nix` が確かめる

#### 登録（冪等。更新時も毎回走る）

```sh
./nix/scripts/bootstrap-claude-statusline.sh
```

フックとまったく同じ事情で、**登録**だけが `settings.json` 側に残る。
スクリプト本体は Nix が配置し、`.statusLine` をそこへ向けるのがこのコマンド。
冪等で、他のキーは保持する。別の statusLine が設定されていたら元の値を
表示してから置き換える。

> ⚠️ `/statusline` で作った実ファイルが既に `~/.claude/statusline-command.sh` に
> 在るマシンでは、初回の switch が `would be clobbered` で止まる。
> 先に消す（または `-b` を付けて退避する）こと。

### footer に会話のチケットと PR と cc-page のリンクを出す

会話の中で触れた Dev Tracker のチケット（`TKT-n` / `WRK-TKT-n`）と GitHub の PR、cc-page のページを、
プロンプト下の footer にクリックできるバッジとして並べる。

```
⏵⏵ bypass permissions on (shift+tab to cycle) · TKT-12 · 📄0003 · dotfiles#34 · claude-skills#5 · TKT-9
```

Claude Code の `footerLinksRegexes`（2.1.176〜）を使う。turn の終わりに、その turn の
出力（tool の結果と Claude の応答の文章）を正規表現で走査し、当たったものをバッジにする。

- 並ぶのは今の branch の PR バッジ（組み込み）込みで最大 5 個。新しいものが先頭に入り、
  6 個目が来ると一番古いものが落ちる。同じ URL は 1 個にまとまる。落ちたものも、cc-pages の会話のトップページに残る
  （[溢れたリンクを会話のトップページに残す](#溢れたリンクを会話のトップページに残す)）
- ユーザーが打った文は拾わない。Claude が応答で同じリンクに触れれば拾う
- `/clear` で消え、resume すると transcript の末尾から作り直す
- `settings.json` を書き換えると、実行中の session にも次の turn から効く
- 問いの上に footer の 2 行を出す mod も、同じ `footerLinksRegexes` を本体と同じ決まりで読む。
  規則を足せば、問いの上にも同じバッジが出る

| 項目 | 拾うもの | バッジ |
| --- | --- | --- |
| チケット | ID と `https://app.notion.com/p/…` が同じ行に並ぶもの（`pjp ticket` の書き込み系の出力 `TKT-n: …  URL`、応答の `TKT-n: URL` や `[TKT-n](URL)`） | `TKT-12` |
| PR | `https://github.com/<owner>/<repo>/pull/<番号>`。`pjp ticket list` の行（空白 2 つ + `TKT-n` で始まる）に載るものは外す | `dotfiles#34` |
| cc-page | `http://localhost:<port>/p/<セッション>/<番号>-<題>`（`cc-pages new` の出力の JSON の `url`、応答の `→ URL` の行、`[…](URL)`）。`<port>` はこのマシンの cc-pages の port。セッションの top（`/p/<セッション>/`）・ほかの port・`%XX` に符号化された URL は拾わない | `📄0003` |

値は `nix/files/claude/footer-links.json`。この形にしている理由:

- チケットの URL はタイトルの英数字の部分と 32 桁の id でできていて、`TKT-n` を含まない。
  label に ID を出すため、ID と URL が同じ行に並ぶ形を拾う。間に別の ID を挟んだ URL とは組ませない
- url の `{名前}` に差し込む値は `encodeURIComponent` されるので、URL を丸ごと 1 つの
  placeholder で差し込めない。owner・repo・番号や、Notion の page の部分、cc-page のセッションと
  ページを別々に取って組み直す
- 会話の始めに打つ `pjp ticket list` には、他のチケットの PR が載る。素朴に拾うと関係の無い PR が
  毎回 footer に居座るので、否定の後読みで外している
- 本体も mod も、url の型紙の `{…}` を `x` にして読んだ origin（scheme・host・port）と違う url は捨てるので、
  cc-page の port は型紙に書くしかない。port はマシンごとに `dotfiles.ccPages.port`
  （[待ち受けの port を変える](#待ち受けの-port-を変える)）で変わるので、`footer-links.json` には
  `@ccPagesPort@` と書き、home-manager がこのマシンの port（`null` なら cc-pages の既定の 7777）で埋めて
  `~/.local/state/dotfiles/claude-footer-links.json` を作る（`home/modules/claude.nix`）
- cc-page の題には日本語が入る。cc-pages の題の部分は文字と数字と `-` だけ（英字は小文字）なので、
  ASCII では英小文字・数字・`-` のほか（JSON の `"`、Markdown の `)`・`]`、空白、`/`・`#` など）で止め、
  ASCII の外では一般句読点（`…`・`“”` など）と和文・全角の句読点・括弧・空白で止める。Claude Code は
  `u` フラグなしで RegExp を作るので、`\p{L}` は使えない
- `%XX` に符号化された cc-page の URL（ブラウザのアドレス欄の写しなど）は、拾うと `encodeURIComponent` で
  二重に符号化されて開けない。後ろに `%` か題の文字が続くときは、途中で切った一致も作らずに拾わない
- cc-page の url は、末尾に `/` を付けたページの正規の形にする（cc-pages は `/` の無い形を 301 でここへ
  送る）。本文の URL に `/` があっても無くても、同じバッジにまとまる
- `footerLinksRegexes` は user / flag / managed の settings からしか読まれない。repo の
  `.claude/settings.json` に置いても効かない

> ⚠️ tool の出力に出たリンクは何でも拾う。PR の URL を多く含む docs を読むと、5 枠がそれで
> 埋まる。前のチケットを `pjp ticket show` で読むと、そこに載る PR と cc-page も拾う。作業中のチケットは
> `pjp ticket` を打つたびに出力に出るので、すぐ先頭へ戻る。

正規表現の当たり方は `nix/tests/claude-footer-links.test.mjs` が、port を埋めた状態ファイルの中身は
`nix/tests/claude-footer-links.nix` が確かめる（[テスト](#テスト)）。
Dev Tracker の ID の prefix を増やしたら（新しい workspace）、`footer-links.json` とテストの両方に足す。

#### 登録（冪等。更新時も毎回走る）

```sh
./nix/scripts/bootstrap-claude-footer-links.sh
```

statusLine と同じ事情で、値は `settings.json` にしか書けない。skill-overrides と同じく、
home-manager が `~/.local/state/dotfiles/claude-footer-links.json` に値（cc-page の規則の port を埋めたもの）を
置き、このコマンドが `.footerLinksRegexes` を丸ごと置き換える。このキーは dotfiles が持つので、手で足した項目も
次の実行で消える。足したいなら `footer-links.json` に書く。

`dotfiles.ccPages.port` を変えたら、switch で状態ファイルの cc-page の規則が新しい port になり、このコマンドが
`settings.json` へ写す（`~/dotfiles/setup --update` なら続けて走る）。写すまで、footer は前の port のページを拾う。

#### 溢れたリンクを会話のトップページに残す

footer のバッジは 5 個まで（Claude Code の本体が決めていて、設定では増やせない）で、長い会話では前に出たリンクが押し出されて
辿れなくなる。そこで Stop フック（`nix/files/claude/hooks/footer-links-archive.sh`）が turn の終わりごとに、会話に出たリンクを全部
cc-pages の会話のトップページ（`/p/<会話>/`）の「リンク」の節に残す。status line の先頭の `📄top`（[statusLine](#statusline)）から
開ける。footer の 5 枠と規則は変えない（footer には今までどおり出る）。

- 拾うのは footer と同じ文（Claude の応答の文章と tool の結果。ユーザーが打った文・subagent・thinking・tool の入力は拾わない）に、
  footer と同じ規則（`settings.json` の `footerLinksRegexes`）を当てたもの。footer と違い、文を末尾 8192 字に切らず、一致も 1 つの
  文の 1 つの規則で前から 1000 件まで見る（全部を残すのが役目なので）。1000 件を超えた文は、footer が見る末尾 8192 字の分も足す
  （footer に出たものは必ず残る）
- 組（PR・チケット・cc-page・その他）は URL の形で付ける。cc-page は、footer の cc-page の規則と同じ port（このマシンの cc-pages）の
  ページ
- 渡すのは `cc-pages link --session <session_id> --stdin`（1 行 1 件の JSON Lines。URL・label（200 字まで）・組・出どころ（応答か
  tool か）・時刻）。同じ URL は cc-pages が 1 つにまとめる。cc-pages は 1 回の入力の 16 MiB を超えた分を読まないので、1 回 1 MiB
  までに分けて順に打つ
- 本体（隣の `footer-links-archive.mjs`）は node で書いていて（footer の規則は JavaScript の RegExp）、PATH の node（mise が入れる
  言語ランタイム。Node 18 以上）で動く。home の閉包には node を入れない。hook は `/` に移ってから node を起こすので、PATH の node が
  mise の shim でも、会話の cwd の設定（repo が pin した古い版など）に左右されない
- 会話ごとの控え（transcript のどこまで読んだか）は `${XDG_STATE_HOME:-~/.local/state}/pjp-footer-links-archive/sessions/<session_id>.json`。
  次の turn は続きの完全な行だけを読む（書きかけの最後の行は次に回す）。分けて打った全部を cc-pages が受け取ってから控えを進めるので、
  失敗した分は次の turn に渡し直す。transcript が縮んだ・別のファイルに替わったら初めから読み直す。30 日より古い控えは消す（消した会話を
  resume すると、初めから読み直して同じものを渡す）
- 入れる前から続いている会話も、入れた後の最初の turn で初めから読んで全部渡す
- Esc で止めた turn（Stop が来ない）の分は、次の turn にまとめて渡す。Stop の時点では最後の応答がまだ transcript に書かれていない
  ことがある（2.1.321 で見た）ので、Stop の入力の `last_assistant_message` にも規則を当てて渡す
- hook は裏で走り（`async: true`）、turn の終わりを待たせない。何が起きても何も出さず、終了コード 0 で終わる

| 状況 | hook |
| --- | --- |
| `cc-pages` が PATH に無い（取れないマシン）・`CC_PAGES_DISABLE` が空でない・`node` が PATH に無い | transcript を読まずに何もしない |
| `cc-pages` が `link` を知らない（古い） | 控えを進めず、その binary の間は transcript を読まない。build し直すと（`bootstrap-cc-pages.sh`。`--update` で走る）、溜まった分をまとめて渡す |
| `claude -p` の会話 | 終わりで裏の hook が止められることがある。控えは進まないので、resume して turn を進めると続きから渡る |

1 つの会話を手で流すとき（終わった会話を埋める・試す）は、session id と transcript を渡す。初めから読み、拾った数と cc-pages の答えを
stderr に出す（cc-pages が失敗すれば終了コード 1）。

```sh
~/.claude/hooks/footer-links-archive.sh --session <session_id> --transcript ~/.claude/projects/<dir>/<session_id>.jsonl
```

登録は `bootstrap-claude-hook.sh`（[フックの登録](#フックの登録冪等更新時も毎回走る)。`--update` で走る）。登録の後に開いた（開き直した）
会話では必ず走る。動いている会話にも、次の turn から効く見込み。Claude Code の file watcher は settings の hook の変更を拾う
（2.1.321 で、動いている会話の `.claude/settings.local.json` に足した Stop の hook が次の turn から走ることを確かめた。ユーザーの
`settings.json` そのものでは試していない。`--settings` で渡したファイルは見張らないので、そちらに足した hook は開き直すまで走らない）。
bootstrap は登録のあと「再起動すると有効になります」と出す（hook の全部に向けた、確かに効く方の言い方）。振る舞いは
`nix/tests/footer-links-archive.test.mjs`（本体）と `nix/tests/footer-links-archive-gate.test.sh`（入口）が確かめる。

### auto-compact の窓を 1M に固定する

Claude Code の auto-compact の窓（会話をこの tokens 数の手前で要約して詰める）を、Opus 5.6（agent-selector の既定）と Opus 5.5 で 1M に固定する。
`nix/files/claude/model-settings.json` に書いた値を、`bootstrap-claude-model-settings.sh`（Windows は runner の手順
`claude-model-settings`）が `~/.claude/settings.json` の `modelSettings` に書く。

```json
{ "modelSettings": { "claude-opus-5-6": { "autoCompactWindow": 1000000 }, "claude-opus-5-5": { "autoCompactWindow": 1000000 } } }
```

- Claude Code は 1M のモデルで、設定の無い（auto の）窓の既定を 400k に下げ始めた。起動時に
  「Autocompact now defaults to 400k tokens」の選択（Apply (all models) / Apply (<モデル> only) / Keep 1M）を出し、答えずに閉じると
  auto のまま 400k で compact する（「Auto now compacts near 400k tokens · /autocompact 1m to opt out」と出る）
- `modelSettings.<モデル>.autoCompactWindow` に数を書くと、それが auto の既定より先に効く。選択の「Keep 1M」も `/autocompact 1m` も、
  user の `settings.json` のこのキーに同じ値を書く。`~/.claude-<名前>/settings.json` は `~/.claude/settings.json` への symlink なので、
  `claude-<名前>` のアカウントにも同じ値が効く
- 書くのはファイルにあるモデル・キーだけ。同じモデルのほかのキー（Claude Code が書く値）とほかのモデルは残す。ファイルから外した
  キーは消さない（戻すなら `/autocompact auto`）。モデルを足すときは `model-settings.json` に足す（キーは `/autocompact` が書く名前。
  Opus 5.6 は `claude-opus-5-6`、Opus 5.5 は `claude-opus-5-5`）。Claude Code 2.1.354 は、Opus 5.5 に保存した窓（と effort）を Opus 5.6 に
  引き継がないので、新しいモデルを既定にするときは、そのモデルの行も足す
- 選択で Apply を選ぶとこのキーが下がり、次の setup で 1M に戻る（setup は元の値と書いた値を並べて出す）
- 環境変数 `CLAUDE_CODE_AUTO_COMPACT_WINDOW` があると、それが settings より先に効く（dotfiles は置かない）

先に書いておけば選択が出なくなるか（Claude Code 2.1.334 の本体を読んで確かめた。docs には書かれていない）:

- **選択は出る。** 起動時の選択は、窓の既定が下がったモデルで、アカウントごとに 1 回出る（出したことを `~/.claude.json` の
  `lowerAutoWindowAskedOf` に残し、2 回目からは出さない）。settings に数を書いてあっても、選択の「Keep」の札が「Keep 1M」の
  まま出る
- **答えずに閉じても 1M のまま。** 閉じたときは何も書かず、窓は settings の数（1M）で決まる。auto の既定を下げる処理も、settings の
  数が下げた既定より大きければ下げない
- 会話の途中に出る別の申し出（「We recommend compacting earlier」）も、settings に数を書いてあっても出うる。答えの記録は
  `~/.claude.json` の `autoCompactOffer`（dotfiles では管理しない）
- hc の子とハブが選択で止まったときは Keep 1M を選んでよい（`pjp-hc-child` の `references/common.md` の「答えてよい範囲」）

### Claude のセッションだけ git の設定を変える

Claude のセッション（Bash tool）の git にだけ、次の 2 つを効かせる。自分の手元の
ターミナルの素の git は変わらない（fetch 系の abbr / alias だけは、同じ option で
[git gh](#fetch-系を-gh-の資格情報で通す-git-gh) を使う。hc の core が立てる端末と `hc exec`・`hc run` の子には、同じ option で
GitHub の組だけが入る。署名はそのまま。[hc の core の env と hc の子の PATH](#hc-の-core-の-env-と-hc-の子の-path)）。

- **commit を無署名にする**（いつも）
- **GitHub へは gh の資格情報（HTTPS）で通す**（host option `dotfiles.agents.gitViaGh.enable`、既定 true）

同じ option で、Claude Code が plugin の marketplace と plugin を取る前に打つ ssh の確認（1Password の承認が出る）も
止める（[plugin の marketplace と plugin も https で取る](#plugin-の-marketplace-と-plugin-も-https-で取る)）。

#### commit を無署名にする

このマシンの git は 1Password の `op-ssh-sign` で署名する（[前述](#git-について)）。
署名のたびにホスト側 Windows の 1Password が承認ダイアログを出すため、Claude に
commit させるとそこで止まる。**Claude のセッションからの commit だけ**署名を外す。
tag も同じダイアログで止まるので併せて落とす。

> ⚠️ branch protection の "Require signed commits" が有効な repo では、Claude が作った
> commit は push で弾かれる。Claude が rebase / amend した既存 commit の署名も落ちる。

Claude の commit では 1Password の承認の画面は出ないので、[1Password の SSH 承認を知らせるフック](#1password-の-ssh-承認を知らせるフック)
も素の `git commit` には当たらない（`-S` や `git -c commit.gpgsign=true` で署名するときだけ当たる）。

#### GitHub へは gh の資格情報（HTTPS）で通す

ssh の remote への push / fetch は、WSL では `ssh.exe`（1Password の agent）を通る
（[ssh について](#ssh-について)）。そのため interop が外れると `Exec format error` で落ち、
通っても 1Password の承認ダイアログで止まる。gh は HTTPS の API で動くのでどちらにも依らない。
そこで Claude のセッションでは、GitHub の ssh の URL を https に読み替え、資格情報を gh から取る。

| git の設定 | 値 | 効き方 |
| --- | --- | --- |
| `url.https://github.com/.insteadOf` | `git@github.com:` と `ssh://git@github.com/` | fetch と push の両方で URL を読み替える。origin の URL は書き換えない |
| `credential.https://github.com.helper` | `!gh auth git-credential` | gh の token を git に渡す |

Claude は素の `git push` を打つだけでよい。skill が打つ `git push -u origin …` も
HTTPS になり、origin 名のまま通るので `origin/<branch>` も普段どおり進む。

読み替わるのは `git@github.com:` と `ssh://git@github.com/` で始まる URL だけ。ssh の
ホスト別名（`~/.ssh/config` の `Host` で付けた名前）や `gist.github.com` の remote は
今までどおり ssh を通る。別名は別アカウントの鍵を使うためのものなので、gh の token
（1 アカウント分）に寄せないのはむしろ都合がよい。

**前提は gh にログイン済みであること**（`gh auth login --web -h github.com -p https -s workflow`。「Authenticate Git with your GitHub credentials?」は n。下の workflow scope も最初から付ける）。gh 自体は `home/modules/packages.nix` が入れる
（以前は mise の `github-cli` で入れていた。mise 側が残っていても動き、PATH の先にある方が
使われる）。gh が無い・未ログインなら
bootstrap が警告し、`setup` の最後の[警告のまとめ](#途中の警告のまとめ)にも出す。git の設定ファイルに
別の credential helper があるときも警告する（gh より先に呼ばれ、gh の token がそちらにも
保存されるため）。
gh にログインしないマシンは option を false にすると、今までどおり ssh を通る。

```nix
# dotfiles-private に登録したファイルか、~/dotfiles/flake.nix に足したホストの mkHome
agents.gitViaGh.enable = false;
```

> ⚠️ gh の token に **workflow scope** が無いと、`.github/workflows/` を変える push を
> GitHub が拒否する（`refusing to allow an OAuth App to create or update workflow … without
> 'workflow' scope`）。新しいマシンの手順と案内の文は、ログインの 1 行に `-s workflow` を入れて最初から付ける。
> `-s workflow` なしでログイン済みのマシンは `gh auth refresh -h github.com -s workflow` で足す。
> script はログインも refresh もしない（token の権限を広げるかは人が決める）。
> `-p https` は、gh の `git_protocol` を https にするため（ssh にすると `gh repo clone`・`gh pr checkout` が ssh の URL を使い、
> 1Password の agent の承認が出るか落ちる）。「Authenticate Git with your GitHub credentials?」は n と答える。
> github.com の credential helper は gitViaGh が持つので gh に書かせない（`nix shell` の gh で入ると、一時のパスが git の設定に残る）。
> Windows の bootstrap は `--git-protocol ssh --skip-ssh-key` のまま（[`win/README.md`](../win/README.md)）。

#### plugin の marketplace と plugin も https で取る

gitViaGh のマシンでは、`settings.json` の `env` に `CLAUDE_CODE_PLUGIN_PREFER_HTTPS=1` も入れる
（Claude Code の公式の env。[docs の Environment variables](https://code.claude.com/docs/en/env-vars)）。

Claude Code は、source が GitHub（`owner/repo` の形）の marketplace と plugin を git で取る前に、
`ssh -T -o BatchMode=yes -o ConnectTimeout=2 -o StrictHostKeyChecking=yes git@github.com` で鍵が通るかを確かめ、
通れば ssh の URL で、通らなければ https の URL で取る。plugin の自動更新は会話ごとに 1 回、最初の発言から
最大 10 分のどこかで走り、自動更新が on の GitHub の marketplace を取り直すたびにこの確認を打つ。WSL ではその ssh が
`~/.local/bin/ssh` から `ssh.exe` を通るので、1Password の承認が出る（確認は 3 秒で打ち切られる）。

clone と fetch そのものは、上の git の設定ですでに https と gh の token を通っている（`settings.json` の `env` は
Claude Code 自身が打つ git にも届く）。git を通らない確認だけが ssh を直に打つので、`insteadOf` が効かない。
この env があると確認を飛ばし、最初から https の URL で取る。marketplace の追加・更新と、plugin の install・update の
どれにも効く。

- 消えるのは確認（と 1Password の承認）だけで、取れる repo は変わらない。private な repo も、gh の credential helper が
  token を渡すので https で取れる
- https で取れなくても ssh には切り替えない。前提（gh があり、ログイン済み）は上の git の設定と同じで、欠けていれば
  bootstrap が警告する
- helper が gh なのは gitViaGh のマシンだけなので、同じ option に結ぶ。false のマシンでは `env` から消え、
  今までどおり ssh で確かめ、鍵が通れば ssh で取る

Claude Code 2.1.310 で、偽の ssh と偽の gh を PATH の先頭に置き、一時の `CLAUDE_CONFIG_DIR` で `claude plugin marketplace`
を流して確かめた。env なしの add と update は確認を 1 回ずつ打ち、この env があると（シェルの env でも `settings.json` の
`env` でも）1 回も打たなかった。private な repo の add では、`settings.json` の `env` に置いた gh の helper が呼ばれて
clone まで進み、helper を外すと `fatal: unable to get password from user` で clone できなかった（どちらも ssh は呼ばれない）。

起動し直した Claude Code から効く（実行中の会話は、自動更新がまだなら 1 回出ることがある）。

#### 登録（冪等。更新時も毎回走る）

```sh
~/dotfiles/setup --update                 # switch + bootstrap をまとめて
./nix/scripts/bootstrap-claude-env.sh     # env の部分だけ
```

`switch` が望む値を `~/.local/state/dotfiles/claude-env.json` に置き
（`home/modules/claude.nix`）、bootstrap がそれを `~/.claude/settings.json` の `env` へ
git の config を環境変数の形で写す。settings.json は Claude Code 自身が書き換えるので
Nix では置けない（[skill の host option](#claude-code-の-skill-を-host-ごとに止める) と同じ 2 段）。

```json
{
  "managed": [
    "commit.gpgsign",
    "tag.gpgsign",
    "url.https://github.com/.insteadOf",
    "credential.https://github.com.helper"
  ],
  "gitConfig": [
    { "k": "commit.gpgsign", "v": "false" },
    { "k": "tag.gpgsign", "v": "false" },
    { "k": "url.https://github.com/.insteadOf", "v": "git@github.com:" },
    { "k": "url.https://github.com/.insteadOf", "v": "ssh://git@github.com/" },
    { "k": "credential.https://github.com.helper", "v": "!gh auth git-credential" }
  ],
  "managedVars": [
    "CLAUDE_CODE_SHELL",
    "CLAUDE_CODE_PLUGIN_PREFER_HTTPS",
    "CLAUDE_CODE_SEND_FEEDBACK",
    "DISABLE_FEEDBACK_COMMAND"
  ],
  "vars": {
    "CLAUDE_CODE_PLUGIN_PREFER_HTTPS": "1",
    "CLAUDE_CODE_SEND_FEEDBACK": "0",
    "CLAUDE_CODE_SHELL": "/home/pollenjp/.nix-profile/bin/bash",
    "DISABLE_FEEDBACK_COMMAND": "1"
  }
}
```

gitViaGh が false なら `gitConfig` は無署名の 2 組だけになり、`vars` から `CLAUDE_CODE_PLUGIN_PREFER_HTTPS` が消える。
`managed` と `managedVars` は option の値によらず同じ。`CLAUDE_CODE_SHELL` は [Bash tool の shell](#claude-code-の-bash-tool-を-bash-で動かす)
の分、`CLAUDE_CODE_SEND_FEEDBACK`・`DISABLE_FEEDBACK_COMMAND` は [feedback の送信を止める](#claude-の会話からの-feedback-の送信を止める)
分で、どちらも option によらない。settings.json にはこう入る（true のとき）。

```json
"env": {
  "GIT_CONFIG_COUNT": "5",
  "GIT_CONFIG_KEY_0": "commit.gpgsign",
  "GIT_CONFIG_VALUE_0": "false",
  "GIT_CONFIG_KEY_1": "tag.gpgsign",
  "GIT_CONFIG_VALUE_1": "false",
  "GIT_CONFIG_KEY_2": "url.https://github.com/.insteadOf",
  "GIT_CONFIG_VALUE_2": "git@github.com:",
  "GIT_CONFIG_KEY_3": "url.https://github.com/.insteadOf",
  "GIT_CONFIG_VALUE_3": "ssh://git@github.com/",
  "GIT_CONFIG_KEY_4": "credential.https://github.com.helper",
  "GIT_CONFIG_VALUE_4": "!gh auth git-credential",
  "CLAUDE_CODE_PLUGIN_PREFER_HTTPS": "1",
  "CLAUDE_CODE_SEND_FEEDBACK": "0",
  "CLAUDE_CODE_SHELL": "/home/pollenjp/.nix-profile/bin/bash",
  "DISABLE_FEEDBACK_COMMAND": "1"
}
```

git は `GIT_CONFIG_COUNT` / `GIT_CONFIG_KEY_<n>` / `GIT_CONFIG_VALUE_<n>` で渡された
config を **config ファイルより優先する**。そのため効き方がこうなる。

- **Claude のセッション（Bash tool）にだけ効く。** 自分の手元のターミナルからの commit は
  今どおり 1Password で署名され、push も今どおり ssh を通る
- `git commit` 直打ちでも `--amend` でも `rebase --continue` でも `git tag` でも効く。
  「`--no-gpg-sign` を付ける」という指示と違い、忘れる余地が無い

Claude Code 自身も条件によって同じ仕組みで `credential.interactive=false` を注入するが、
**既存の `GIT_CONFIG_COUNT` を読んでその先に足す**実装なので競合しない
（このマシンの Bash tool の env には出ていない。本体に処理があることは確認済み）。

冪等で、`env` の他のキーは保持する。`managed`（と `gitConfig`）のキーを持つ組は
いったん全部外してから `gitConfig` を足し直すので、option を false にすると HTTPS の
3 組が消える。無関係な `GIT_CONFIG_*` の組は順序を保って残し、番号だけ 0 から振り直す
（番号に穴があると git はその手前までしか読まない）。`managedVars`（と `vars`）の名前も
いったん外してから `vars` を足すので、`vars` から外した名前は消える（option を false にすると
`CLAUDE_CODE_PLUGIN_PREFER_HTTPS` が消える）。生成ファイルが無ければ
（この形を置く世代へまだ switch していなければ）警告して飛ばす。`managedVars` と `vars` が
無ければ（`CLAUDE_CODE_SHELL` を足す前の世代）、`GIT_CONFIG_*` だけを書き、switch を促す警告を出す。

**実行中のセッションにも入る**（このマシンでは再起動なしで反映された）。確認は
`env | grep GIT_CONFIG`、または Claude に `git config --get commit.gpgsign`（`false`）と
`git remote get-url --push origin`（gitViaGh なら https）を実行させる。自分のターミナルで
実行すると `true` と ssh の URL のまま。入らなければ再起動する。

この振る舞い（option どおりの書き直し・警告）と状態ファイルの中身は、`nix/tests/` のテストが
flake の `checks` で確かめている（[テスト](#テスト)）。

#### 採らなかった案

無署名:

| 案 | 却下理由 |
| --- | --- |
| `CLAUDE.md` に「`--no-gpg-sign` を付ける」と書く | soft な指示なので忘れうる。全セッションでトークンも食う |
| repo local に `commit.gpgsign false` | 自分の commit も無署名になる。repo ごとに要る |
| `includeIf "gitdir:~/.herdr/worktrees/"` | worktree の外で Claude が commit すると効かず、逆に worktree で自分が commit すると無署名になる |
| `PreToolUse` で `git commit` を deny | 効くが bash 文字列の解析（複合コマンド・クォート）が要る。env で足りる |

GitHub へは HTTPS:

| 案 | 却下理由 |
| --- | --- |
| `CLAUDE.md` に「push は `https://` の URL で」と書く | soft な指示なので忘れうる。skill は素の `git push` を打つ。URL を直に指定する push は `origin/<branch>` を進めない |
| global の git config（home-manager）に `insteadOf` | 自分の push も 1Password の ssh を通らなくなる |
| `pushInsteadOf`（push だけ読み替える） | fetch / pull は ssh.exe を通るまま |
| 空の `credential.helper=` で file 側の helper を消してから gh を足す | Claude Code が空文字の env を渡さないと `GIT_CONFIG_VALUE_<n>` が欠け、git が `unable to parse command-line config` で全部落ちる。今は file 側に helper が無いので要らない（あれば bootstrap が警告する） |
| gh 未ログインなら HTTPS の組を書かない | 結果が option ではなくその時のログイン状態で決まる。警告だけにする |

### Claude Code の Bash tool を bash で動かす

Claude Code の Bash tool は、`settings.json` の `env` の `CLAUDE_CODE_SHELL` が指す shell で動く
（TKT-192）。値は home-manager の profile の bash（`home.profileDirectory` の `bin/bash`。
このマシンなら `/home/pollenjp/.nix-profile/bin/bash`）で、どのマシンでも入れる（host option は無い）。
登録は[上の git の env](#claude-のセッションだけ-git-の設定を変える) と同じ `bootstrap-claude-env.sh` が行い、
`~/dotfiles/setup --update` で入る。

#### なぜ要るのか

Claude Code（2.1.300 で本体のコードを読んで確かめた）は shell をこう選ぶ。

1. `CLAUDE_CODE_SHELL` が bash か zsh を含み、実行できれば（できなければ `<値> --version` が 0 で返れば）それ
2. `$SHELL` が bash か zsh を含めばそれ
3. それ以外（ログインシェルの fish など）は zsh を先に探し（`which zsh`、次に `/bin`・`/usr/bin`・
   `/usr/local/bin`・`/opt/homebrew/bin`）、無ければ bash

ログインシェルが fish で `/usr/bin/zsh` もあるマシンでは、3. で Bash tool が zsh で動く。Claude が書く
script やテストは bash なので、Bash tool で試した結果と本番が食い違う（glob が何にも合わないと zsh は
`no matches found` で止まる、など）。そこで bash にそろえる。

#### 効き方

- `claude`・`claude-<名前>`（`settings.json` を symlink で共有する）・`c` の alias・`hc run` の
  どれで起動しても、起動した shell によらず効く。`settings.json` の `env` は起動の早い段階で読まれ、shell を
  選ぶより前に入る（`claude -p --settings` に同じ `env` を渡し、Bash tool の中で `BASH_VERSION` が出ることを確かめた）
- Bash tool は最初に snapshot を作る。bash なら `bash -c -l` で `~/.bashrc` を source する（zsh なら `~/.zshrc`）。
  home-manager の `.bashrc` は先頭で非対話なら return するので、alias（`cat=bat`・`grep=rg` など）と
  `initExtra` の関数は Bash tool に入らない
- shell は Claude Code の起動時に決まる。実行中のセッションは、起動し直すまで前の shell のままのことがある
  （plugin の入れ替えで snapshot を作り直すときは選び直す）
- 端末で `CLAUDE_CODE_SHELL=… claude` と渡しても、settings の `env` が後から上書きする（起動時の env に zsh、
  `--settings` の `env` に bash を渡すと bash で動いた）。1 回だけ別の shell で動かすなら
  `claude --settings '{"env":{"CLAUDE_CODE_SHELL":"/usr/bin/zsh"}}'`（`--settings` の `env` は `settings.json` より後に入る）

確認は、起動し直した Claude に `echo "$BASH_VERSION"` を実行させる（bash なら版が出る。zsh なら空）。
起動するときに `--debug` を付けると、ログに `Using shell override: <値>` と `Creating shell snapshot for bash` が出る。

#### 値を profile の bash にする理由

profile のパスは世代を切り替えても変わらず、置き場所とユーザー名は home-manager が決めるので、
マシンが変わっても合う。bash は `programs.bash`（`home/modules/bash.nix`）が profile に入れる
（`programs.bash.package` の既定は `bashInteractive`）。`programs.bash.enable` を false にするか
`programs.bash.package` を null にすると指す先が無くなるので、評価で止める（assertion）。

パスが実行できないとき（switch より前など）、Claude Code はログに出すだけで zsh を探し直すので、
bootstrap が警告し、`setup` の最後の[警告のまとめ](#途中の警告のまとめ)にも出す（env には書く）。

| 値の案 | 却下理由 |
| --- | --- |
| `bash`（PATH で引く） | 起動したときの PATH 次第で `/usr/bin/bash`（5.2）や macOS の `/bin/bash`（3.2）になる。起動のたびに `bash --version` を 1 回起こす |
| Nix store の bash（`${pkgs.bashInteractive}/bin/bash`） | flake.lock を上げるたびにパスが変わり、bootstrap より先に古い世代を GC すると消えて、黙って zsh に戻る |
| `/bin/bash`・`/usr/bin/bash` | NixOS には無く、macOS は bash 3.2 |

#### 置き場所で採らなかった案

| 案 | 却下理由 |
| --- | --- |
| fish の設定や `home.sessionVariables` で export する | fish や login shell を通らない起動（IDE の拡張・デスクトップアプリ・hook や cron からの `claude -p`）に効かない。Claude 以外のプロセスにも漏れる |
| `claude-<名前>` の wrapper で export する | 素の `claude`・`c` の alias・`hc run` で起こす `claude` に効かない |
| 新しい状態ファイルと bootstrap を足す | `settings.json` の `env` を 2 つの script が書くことになり、setup の手順も 1 つ増える |

### Claude の会話からの feedback の送信を止める

`settings.json` の `env` に `CLAUDE_CODE_SEND_FEEDBACK=0` と `DISABLE_FEEDBACK_COMMAND=1` を入れ、Claude の会話から
Anthropic へ feedback を送る口を止める（Claude Code の公式の env。[docs の Environment variables](https://code.claude.com/docs/en/env-vars)）。
どのマシンでも入れる（host option は無い）。登録は[上の git の env](#claude-のセッションだけ-git-の設定を変える) と同じ
`bootstrap-claude-env.sh` が行い、`~/dotfiles/setup --update` で入る。Windows は runner の手順 `claude-env` が同じ 2 つを足す
（[`win/README.md`](../win/README.md)）。

| env | 止めるもの |
| --- | --- |
| `CLAUDE_CODE_SEND_FEEDBACK=0` | Claude が下書きする feedback（SendFeedback の tool）。`1` にしても権限は与えず、ほかの止める手が先に効く |
| `DISABLE_FEEDBACK_COMMAND=1` | `/feedback` と、同じ口で送る `/bug`・`/share`。Claude が下書きする feedback も止める |

Claude が下書きする feedback は、tool が失敗し続けたとき・頼まれたことができないとき・誤りを指摘されたときなどに Claude が書き、
`~/.claude/feedback/drafts/` に溜めて入力欄の上にカードで出す。カードの `2` を 2 回押すか、`/feedback` の一覧から送ると、
会話の transcript も付けて Anthropic へ送りうる（[docs の SendFeedback tool behavior](https://code.claude.com/docs/en/tools-reference#sendfeedback-tool-behavior)）。

- `DISABLE_FEEDBACK_COMMAND=1` だけでも下書きは止まる。`CLAUDE_CODE_SEND_FEEDBACK=0` も置くのは、`/feedback` を手で使いたくなって
  `DISABLE_FEEDBACK_COMMAND` を外しても、下書きは止めたままにするため
- `settings.json` の `env` は、`claude`・`claude-<名前>`（`settings.json` を symlink で共有する）・`hc run`・T3 Code のどれで起こしても
  効き、起動した shell によらない（[Bash tool の shell](#claude-code-の-bash-tool-を-bash-で動かす) と同じ）
- 起動し直した Claude Code から効く（`settings.json` の `env` は保存すると実行中の会話にも入るが、起動したときに読む機能は前の値のまま）

確認は、起動し直した Claude に `env | grep FEEDBACK` を実行させる（`CLAUDE_CODE_SEND_FEEDBACK=0` と `DISABLE_FEEDBACK_COMMAND=1` が出る）。

### Claude Code の自動更新を止める

`settings.json` の `env` に `DISABLE_AUTOUPDATER=1`・`DISABLE_INSTALLATION_CHECKS=1`・`FORCE_AUTOUPDATE_PLUGINS=1` を入れ、Claude Code に自分で版を
上げさせない（Claude Code の公式の env。[docs の Environment variables](https://code.claude.com/docs/en/env-vars)）。版は dotfiles が決める
（`nix/pkgs/claude-code/releases.json`。Windows も同じ版。[`claude` は Nix の package で入れる](#claude-は-nix-の-package-で入れる)）。どのマシンでも入れる
（host option は無い）。登録は[上の git の env](#claude-のセッションだけ-git-の設定を変える) と同じ `bootstrap-claude-env.sh` が行い、`~/dotfiles/setup --update`
で入る。Windows は runner の手順 `claude-env` が同じ 3 つを足す（[`win/README.md`「Claude Code」](../win/README.md#置き場所と自動更新)）。

| env | すること |
| --- | --- |
| `DISABLE_AUTOUPDATER=1` | 裏の自動更新を止める。package manager の置き場所でない claude（store の中・Windows の `%LOCALAPPDATA%\Programs\claude-code`）は、自分を native の install と読み、新しい版を `~/.local/share/claude/versions` に落として `~/.local/bin/claude` を張り、固定した版から外れる。`claude update` を手で打てば上がる（dotfiles は打たない） |
| `DISABLE_INSTALLATION_CHECKS=1` | native の置き場所の警告（`~/.local/bin` が無い・`claude install` を勧める）を出さない |
| `FORCE_AUTOUPDATE_PLUGINS=1` | `DISABLE_AUTOUPDATER` が一緒に止める plugin の自動更新は続ける |

- Linux の `nix/pkgs/claude-code` は包みでも同じ値を立てる（settings.json を書く前に起こした claude・`CLAUDE_CONFIG_DIR` を替えた claude にも効く）
- 起動し直した Claude Code から効く。確認は `claude doctor`（`Auto-updates: disabled (set by env: DISABLE_AUTOUPDATER)` が出る）

### Claude Code の skill を host ごとに止める

使う skill はマシンごとに違う。例えば会社のマシンでは Notion Dev Tracker の
`pjp-dev-tracker` を発火させず、代わりに `cc-pages` が入っていれば簡易タスク管理の
`pjp-cc-pages-tracker` を使いたい。その宣言は host option
**`dotfiles.devTracker.enable`**（`minimum` では既定で false で、使うマシンだけ true。`all` では既定で true。旧 `dotfiles.claude.devTracker.enable` も後方互換エイリアスあり）と **`dotfiles.ccPages.enable`** に置き、2 層を揃えて切り替える。

| 層 | `devTracker = true` | `devTracker = false` かつ `ccPages = true` | どちらも `false` | 決める場所 |
| --- | --- | --- | --- | --- |
| `~/.claude/CLAUDE.md` の「タスク管理」の節 | `INSTRUCTIONS.dev-tracker.md` を連結 | `INSTRUCTIONS.cc-pages-tracker.md` を連結 | 無し | `home/modules/claude.nix`（`agy.nix`・`codex.nix` も同じ 3 択） |
| `skillOverrides.pjp-dev-tracker` | `"on"` | `"off"` | `"off"` | `bootstrap-claude-skill-overrides.sh` |
| `skillOverrides.pjp-cc-pages-tracker` | `"off"` | `"on"` | `"off"` | `bootstrap-claude-skill-overrides.sh` |

2 層とも切るのは、片方だけだと壊れ方が悪いため。節だけ残ると Claude が無い skill を
探しに行き（off の skill を呼ぶと「override を外せ」というエラー文が返る）、skill だけ
残ると節が無くても description で発火する。Antigravity (`agy`) と Codex CLI は `skillOverrides` を持たないため、`agy-skills.json` / `codex-skills.json` の `disabledSkills` に除外 skill を書き出し、`bootstrap-agent-skills.sh` 等で配置自体を省く。

同じ生成 JSON に、option を持たない key **`pjp-t3-hub`**（claude-skills の T3 Code のハブの skill）も載せ、どのホストでも
いつも `"off"` にする。Linux の会話と herdr-app の会話には出さず、Windows の T3 Code の会話だけが、T3 の Launch arguments の
`--settings`（`win/claude-code/t3/settings.json`）で on にする（flag settings は user の settings.json より強い。
[win/README.md の「Claude Code の設定」](../win/README.md#claude-code-の設定)）。Windows の runner の `claude-skill-overrides` も
同じ key と値を書く。

#### 値の置き場

- グループ `minimum` の既定は false（使わない。`all` なら true）。**Dev Tracker を使うマシンだけ** `mkHome` に `devTracker.enable = true;` を書く
  （skill は agent-skills-private にあるので `privateSkills.enable` とエージェント 1 つ以上も要る）: dotfiles-private に登録したファイル、
  `~/dotfiles/flake.nix` に足したホスト（[前述](#足したホストに書く値)。雛形の `tmp` の例は true を書く）。公開の登録簿では検証用の
  `sandbox` だけが true
- 型のホスト（`--host <型>`）で当てたマシンでは使わない（前は既定が true で、ローカル flake の雛形の `local` が false を書いて
  いた。[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)）

#### 反映（冪等。更新時も毎回走る）

```sh
~/dotfiles/setup --update                            # switch + bootstrap をまとめて
./nix/scripts/bootstrap-claude-skill-overrides.sh    # skillOverrides の部分だけ
```

`switch` が置くのは 2 つ。連結済みの `~/.claude/CLAUDE.md` と、skillOverrides に流す値を
書いた `~/.local/state/dotfiles/claude-skill-overrides.json`（`{"pjp-cc-pages-tracker":"off","pjp-dev-tracker":"off","pjp-t3-hub":"off"}`）。
settings.json は Claude Code 自身が書き換えるので Nix では置けず（フック / statusLine /
env と同じ事情）、この JSON を `bootstrap-claude-skill-overrides.sh` が jq で
`.skillOverrides` へ merge する。

- **`switch` だけでは settings.json に届かない。** CLAUDE.md だけ変わった状態が一時的に
  あり得る。`setup --update` なら bootstrap まで走るので揃う
- 生成 JSON に載っている key（今は `pjp-cc-pages-tracker`・`pjp-dev-tracker`・`pjp-t3-hub`）だけ上書きし、他は残す。user の settings.json の
  この key は option が正で、手で書き換えても次の update で戻る。同じ script が書くほかの key（pack の skill・
  claude.ai から同期された skill）は[次節](#skill-の一覧を枠に収める-pack-と同期された-skill)
- `/skills` での切り替えは、その project の `.claude/settings.local.json` に保存され、user の
  settings.json より優先される（公式 docs `skills` の「Override skill visibility from settings」）。
  update では戻らない
- 生成 JSON が無い（option を持つ世代へまだ switch していない）ときは警告して、この key の分だけ飛ばす
- 実行中の Claude Code には効かない。新しい session で `/skills` を見ると状態が判る

#### 確認

```sh
jq .skillOverrides ~/.claude/settings.json      # "pjp-dev-tracker": "off" なら止まっている
grep -c 'タスク管理' ~/.claude/CLAUDE.md          # 0 なら節が無い
```

#### 採らなかった案

| 案 | 却下理由 |
| --- | --- |
| SKILL.md の `disable-model-invocation: true` | skill は git で全マシンに配られるので、使うマシンでも止まる |
| `permissions.deny` に `Skill(pjp-dev-tracker)` | 呼ぼうとした時点で止める仕組みなので description は context に残り、毎回発火してから拒否される。rule も settings.json にしか書けず、host ごとの宣言の置き場は解決しない。CLAUDE.md の節も残る |
| `PreToolUse` フックで `Skill` の `pjp-dev-tracker` を deny | 上と同じく反応型。加えて hook script と登録の改修が要る |
| skill 側で印（env）を見て何もしない | 毎回 SKILL.md を読み込む token を払い、降りるかどうかを Claude の判断に委ねる |
| `bootstrap-claude-skills.sh` に除外リストを足して symlink を張らない | skill のファイルまで消えるが、skillOverrides で見えなくなる以上、ファイルの有無まで気にする理由が無い |
| `home.activation` で settings.json を書く | Claude Code 所有のファイルを switch が書くことになり、「Nix 管理か否か」の線が崩れる |
| CLAUDE.md を 1 ファイルのまま Nix でマーカー間を切り抜く | Nix の `builtins.match` は複数行の切り抜きが書きづらく、節を編集したとき黙って壊れうる |

経緯は [ADR 007](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/007_claude_skill_host_option_20260926T130250JST/README.md)。

### skill の一覧を枠に収める (pack と同期された skill)

Claude Code は、使える skill の名前と説明の一覧を毎ターン context に入れる。一覧は context の 1% の枠に収められ、
あふれると呼ばれた回数の少ない skill から説明が落ちる（名前は残る）。説明が落ちた skill は、Claude が呼ぶきっかけを失う。
そこで、どの会話でも要る skill（常駐）と話題ごとの入口の skill（`pjp-pack-<pack>`）だけを説明つきで見せ、話題ごとの
skill の組（pack）は名前だけにする。`bootstrap-claude-skill-overrides.sh` が `~/.claude/settings.json` の
`skillOverrides` に書く（[前節](#claude-code-の-skill-を-host-ごとに止める)の host option の key と同じ script）。

| 書く key | 値 | 何を読んで決めるか |
| --- | --- | --- |
| pack の skill | `"name-only"`（一覧に名前だけ。Skill tool で名前を指せば呼べる） | `~/.claude/skills/*/SKILL.md` の frontmatter の `metadata` の `pjp-pack`（空白で区切って複数書ける）と、書いた pack の入口 `~/.claude/skills/pjp-pack-<pack>/SKILL.md`（どれか 1 つあればよい） |
| claude.ai から同期された skill（`anthropic-skills:<名前>`） | `"user-invocable-only"`（Claude の一覧から消え、ユーザーは `/` から呼べる） | `~/.claude/skills/synced/*/` と、`claude-<名前>` のアカウントの `~/.claude-<名前>/skills/synced/*/` の skill のディレクトリ |

- pack の割り当ては、各 skill の `SKILL.md` に書く（`metadata:` の下の `pjp-pack: <pack>`。話題をまたぐ skill は
  `pjp-pack: notion docs` のように空白で区切って複数書き、先頭が主の pack。書き方は `nix/files/claude/skills/README.md`）。
  割り当ての表は持たない。入口の skill（pack の目録）は `claude-skills` にある
- 書いた pack のどれかに入口があれば名前だけにする（主の pack かどうかは問わない）。どの pack にも入口が無い skill は名前だけに
  しない（呼ぶきっかけが消えるため）。入口が 1 つも無い（`claude-skills` を取れないマシン・入口がまだ無い版）なら 1 行出す
  だけ、ほかの pack の入口はあるのに書いた pack の入口が無いなら、入口の無い pack ごとに警告する（説明つきのまま残す skill と、
  ほかに書いた pack の入口から辿れるので名前だけにする skill を分けて出す）
- `pjp-pack` の値に pack の名前として読めないもの（大文字・記号・列の書き方など）が 1 つでもあれば、ほかの名前の入口があっても
  その skill は説明つきのまま残す（警告する）。同じ名前を 2 度書いた重なりは 1 つにまとめる
- frontmatter に `disable-model-invocation: true` がある skill も名前だけにしない（入口の目録には載るが、Claude が自分では
  呼ばない作りのまま残す）。前に書いた `name-only` は戻す
- claude.ai から同期された skill は plugin ではなく、Claude Code が `~/.claude/skills/synced/<bucket>/` に同期する skill。
  `enabledPlugins` の `"anthropic-skills@synced": false` では切れない（Claude Code 2.1.316 で確かめた）。名前は同期された
  ディレクトリから読むので、新しいマシンでは Claude Code を一度起こして同期させた後の `setup --update` から効く
- plugin の skill（superpowers など）には `skillOverrides` が効かない（`/skills` で locked by plugin）ので書かない。
  mod を兼ねる skill（`.claude-plugin/plugin.json` がある）も同じ
- 起動中の session には届かない（一覧は session の始めに送られる）。新しい session か `/compact` の後から効く

#### 書いた key の控えと戻し

書いた key と値は `~/.local/state/dotfiles/claude-skill-overrides.applied.json` に控え、流すたびに今の値と比べて決める。

| `settings.json` の今の値 | 書きたい値がある | 書きたい値が無くなった（書いた pack の入口が全部消えた・pack から外れた・同期された skill が消えた） |
| --- | --- | --- |
| 無い | 書く | — |
| 書きたい値と同じ | 控える（前から手で書いてあった同じ値も控え、あとで戻すことがある） | — |
| 控えた値と同じ | 書きたい値に書き換える | 消す（既定の見え方に戻る） |
| それ以外（手で書いた値） | 触らない（stdout に知らせる） | 触らない |

- 見え方を手で変えるなら、key を消すのではなく別の値（`"on"` など）を書く。消すと次の update で書き直す
- project ごとに変えるなら、その project の `.claude/settings.json`（`/skills` の切り替えは `.claude/settings.local.json`）に
  書く。user の `settings.json` より強い
- 起動のときだけ変えるなら `claude --settings '{"skillOverrides":{"pjp-plantuml":"on"}}'`（skill ごとに user の値より勝つ）

#### 確認

```sh
jq .skillOverrides ~/.claude/settings.json                       # 書いた値
jq .keys ~/.local/state/dotfiles/claude-skill-overrides.applied.json   # この script が書いた key
~/dotfiles/setup --steps bootstrap-claude-skill-overrides        # この手順だけ流し直す
```

#### agy (Antigravity) の一覧

agy も、置き場（`~/.gemini/config/skills/`）の skill の名前・場所・説明をどの会話の一覧にも入れる。上限は 20,000 token（1 本ごとに
名前・`SKILL.md` のパス・説明のバイト数の和 ÷ 3 を切り上げて足す。agy 1.6.3 で確かめた）で、超えると大きい skill から場所と説明が落ち、
選ばれなくなる。agy に `skillOverrides` は無いので、配るときに減らす。

- 入口（`pjp-pack-<pack>`）を配る pack の skill には、frontmatter に `disable-model-invocation: true` を足して配る（`pjp render
  build-skill --entries`。どの pack にも入口が無い skill はそのまま）。一覧から消えるが、ユーザーは `/<名前>` で打てる。agy は入口の目録で
  選び、隣の `../<名前>/SKILL.md` を読む。名前だけで指された skill の場所は `~/.gemini/AGENTS.md` に書いてある
- 一部の pack の skill を一覧に戻して起こすなら `agy --add-dir ~/.gemini/config/skills/pjp-pack-<pack>`（`pjp child new --cli agy --pack
  <pack>` はこれを渡す）。入口の dir の中の `.agents/skills/` に、説明だけの小さな `SKILL.md` を置いてある
- 配った後に一覧の大きさを出し、上限の 8 割（16,000 token）を超えたら知らせる（setup の `bootstrap-agy-skills` と、その後に agent-skills の
  skill を配る `bootstrap-agent-skills`、Windows の runner の `agy-skill-list`）。手で見るなら `pjp render agy-list ~/.gemini/config/skills`
- この鍵は agy の公式の文書に無い（同梱の skill の `/swarm` などが使っている）。効かなくなっても、一覧が前の大きさに戻るだけ

Codex CLI は一覧に名前と場所だけを入れる（0.176.0 から）ので、減らさない。

経緯と、Claude Code で確かめた振る舞いは dotfiles-private の `docs/superpowers/specs/2026-11-03-skill-listing-packs-design.md`。
1 つの skill に pack を複数書く形は、同じ所の `2026-11-15-skill-multi-pack-design.md`。

### Notion の宛先を host ごとに選ぶ

Notion へ書く skill（`claude-skills` の `pjp-dev-tracker`・`pjp-notion-authoring`・
`pjp-docs-to-notion`・`pjp-scan-to-notion`）の宛先は、**作業中の repo** で決まる（仕事の org の repo は
仕事の workspace、pollenjp の repo は個人の workspace）。規則は private の `claude-skills` の
`skills/pjp-notion-profile/profiles.toml` の `[routes]` にあり、このマシンだけの規則と、
規則に当たらないときの既定を host option で選ぶ。

| 置くもの | 場所 | 例 |
| --- | --- | --- |
| 共通の規則（repo → プロファイル） | `claude-skills` の `profiles.toml` の `[routes]` | `"<仕事の org>/*" = "work"` |
| このマシンだけの規則（共通の規則より先に見る。例: 会社の PC で pollenjp の repo も work に書く） | そのホストの `mkHome` の `notion.routes`（dotfiles-private に登録したファイルか、`~/dotfiles/flake.nix` に足したホスト） | `{ "pollenjp/*" = "work"; }` |
| 規則に当たらない repo と repo の外で使う既定 | 同じく `notion.profile` | `"personal"` / `"work"` |
| このマシンだけの差し替え | 同じく `notion.override` | `{ personal = { scanData = "https://app.notion.com/p/…"; }; }` |
| プロファイルの値（workspace・ページ・DB の id） | `claude-skills` の `profiles.toml` | `[personal.devTracker]` の `hub = "…"` |
| repo にチケットの ID と URL を書くか | `claude-skills` の `profiles.toml`（マシンだけ変えるなら override） | `[work.devTracker]` の `linkFromRepo = false` |
| API キーを使うプロファイルと、その種類（このマシンでそのプロファイルを API キーで使うとき） | 同じく `notion.tokens`（[下](#notion-の-api-キーの種類を宣言する)） | `{ personal = { kind = "integration"; item = null; }; }` |
| API キーの値 | `~/.config/pjp/env`（[マシンローカルの環境変数](#マシンローカルの環境変数-configpjpenv)。ユーザーが `pjp notion-profile set-token <名前>` で入れる） | `PJP_NOTION_TOKEN_PERSONAL=ntn_…` |

見る順番は、このマシンの `routes` → 共通の `[routes]` → このマシンの `profile`（既定）→ 止まる。
各層の中では `owner/repo` の行が `owner/*` の行に勝つが、層の順番が先なので、
このマシンの `pollenjp/*` は共通の `pollenjp/<repo>` にも勝つ。

値を public なこのリポジトリに書かないのは、ページ名入りの URL が出るため。

`devTracker.linkFromRepo` は、`pjp-dev-tracker` が branch 名・PR・commit にチケットの ID と
Notion の URL を書くかを決める真偽値（書かなければ `true`）。work のプロファイルは `false` にしている。
Dev Tracker が個人の private ページの下にあり、チームの repo に書いても他のメンバーは開けないため。
このマシンだけ変えるなら `notion.override = { work = { devTracker.linkFromRepo = true; }; };`（`mkHome` の引数）。

認証の値は host option に持たせない。そのマシンに `PJP_NOTION_TOKEN_<名前>`（環境変数か `~/.config/pjp/env`）が
あればその API キー、無ければ workspace ごとの `ntn login` を使う。変数名はプロファイル名を大文字にし
`-` を `_` にする（personal → `PJP_NOTION_TOKEN_PERSONAL`）。API キーを使うマシンは、どのプロファイルにどの種類の
API キーを使うかだけを `notion.tokens` で宣言する（[下](#notion-の-api-キーの種類を宣言する)）。

**`NOTION_API_TOKEN` は `~/.config/pjp/env` に書かない。** 環境に `NOTION_API_TOKEN` があれば
（repo の devShell が `.env` を読んだときなど）、repo の規則で決まる認証（`PJP_NOTION_TOKEN_<名前>` か
`ntn login`）を通らず、それが何より先に使われる。シェルは `~/.config/pjp/env` を環境へ読み込むので、
書くとどの repo でもそれが勝つ。

#### 値の置き場

dotfiles-private に登録したファイルか、`~/dotfiles/flake.nix` に足したホストの `mkHome` に書く（旧 `claude.notion.*` も後方互換エイリアスあり）。

```nix
notion = {
  profile = "personal";  # 規則に当たらない repo と repo の外
  # このマシンだけの規則 (例: 会社の PC で pollenjp の repo も work に書く):
  #   routes = { "pollenjp/*" = "work"; };
  # このマシンだけプロファイルの値を差し替える (外側はプロファイルの名前。null はキーを消す):
  #   override = { personal = { scanData = "https://app.notion.com/p/…"; }; };
};
```

#### 反映

`switch` が `~/.local/state/dotfiles/notion.json` を置き、`agent-skills-private` の resolver が
それを `profiles.toml` と重ねる。settings.json は触らないので
`switch` だけで揃う（`~/dotfiles/setup --update` でもよい）。

JSON の中身は、上の例（`profile` だけ）なら `{"override":{},"profile":"personal","routes":{}}`。
`routes` のコメントを外すと `"routes":{"pollenjp/*":"work"}` になる。

- profile が `null`（本体の既定）のマシンでは、規則に当たらない repo と repo の外で skill が「宛先が決まらない」と止まる。
  黙って別の workspace へ書かないため
- `routes`（キーと値）と `override`（キー）の綴りは Nix では検査しない。skill が使うときに resolver が止める
- `devTracker.enable = true` なのに profile が無いマシンでは、switch のときに警告が出る
  （`home/modules/agents.nix` の `warnings`）。`pjp ticket` が止まるのに気付けるように
- 古い形の override（`override = { devTracker.linkFromRepo = …; };` のように、外側がキーの名前）が
  残るマシンでも、switch のときに警告は出ない。skill を使った最初に resolver が
  書き直し方（`{ <プロファイル名> = { … }; }`）を出して止まるので、更新するときに書き直しておく

#### Notion の API キーの種類を宣言する

Notion を `ntn login` でなく API キーで使うマシンは、どのプロファイルにどの種類の API キーを使うかを、そのホストの
`mkHome` に書く（dotfiles-private に登録したファイルか、`~/dotfiles/flake.nix` に足したホスト）。値（token）は書かない。

```nix
notion = {
  profile = "personal";
  tokens.personal = {
    kind = "integration";  # "integration" (integration の API キー) か "personal" (個人用アクセストークン)
    item = null;           # 元の値の 1Password の参照。欄まで書く: "op://<vault の ID>/<項目の ID>/<欄の ID>"。分かるまで null
  };
};
```

`mkHome` の引数の `notion` はそのまま `dotfiles.notion` に入るので、`modules` に `{ dotfiles.notion.tokens.personal = { … }; }`
と書いても同じになる。

Windows のホストは、dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` に同じ名前と形で書く (`[notion.tokens.personal]` の下に
`kind`・`item`。旧 `[claude.notion.tokens]` も後方互換エイリアスあり)。runner の手順 `notion-tokens` が同じ中身の `notion-tokens.json` を書き、`%USERPROFILE%\.config\pjp\env` の行と ACL を
確かめて知らせる ([`win/README.md`「Notion の API キーの宣言」](../win/README.md#notion-の-api-キーの宣言-notiontokens))。

| キー | 値 |
| --- | --- |
| `tokens` のキー | プロファイルの名前（`profiles.toml` の名前と同じ形。英小文字か数字で始まり、英小文字・数字・`-` と `_` だけ）。変数名は名前を大文字にし、`-` を `_` にしたもの（personal → `PJP_NOTION_TOKEN_PERSONAL`） |
| `kind` | `integration`（integration の API キー。接続したページにだけ届く狭い token で、秘密を作り直せば古いものが無効になるので回しやすい）・`personal`（個人用アクセストークン。Notion の web で発行し、ユーザーの権限が届く範囲） |
| `item` | 元の値を置いた 1Password の参照。欄まで書く: `op://<vault の ID>/<項目の ID>/<欄の ID>`（セクションがあれば `op://<vault>/<項目>/<セクション>/<欄>`）。そのまま `op read '<item>'` に渡せる、`pjp-op-ref` が出す ID の形の参照。分かるまで `null`。dotfiles は読まず、claude-skills の棚卸しと回す手順が使う |

次のときは評価で止まる: 名前の形が違う・同じ変数になる 2 つの名前（`my-ws` と `my_ws`）・`kind` が 2 つの外・`item` が欄まで書いた
`op://` の参照でない（値そのものを書いたときも。止めるときの文には、書いた字を出さずにプロファイルの名前だけを出す。型の誤りの文は
定義の値をそのまま出すので、`item` の形は型でなく assertions で確かめる）。

`switch` が `~/.local/state/dotfiles/notion-tokens.json` を置く（`notion.json` とは別のファイル。古い resolver が知らない
キーで止まらないように。宣言が無くても `{"tokens":{}}` を置く。`claude.enable`・`agy.enable`・`codex.enable`・`privateSkills.enable` のいずれかが入るマシン）。上の例なら:

```json
{"tokens":{"personal":{"item":null,"kind":"integration","var":"PJP_NOTION_TOKEN_PERSONAL"}}}
```

値はユーザーがそのマシンの端末で入れる（`pjp notion-profile set-token <名前>`。1Password から入れるなら
`op read '<item>' | pjp notion-profile set-token <名前>`）。Claude は `set-token` を打たず、`~/.config/pjp/env` を開かず、値を読まない・
書かない・出さない（`nix/files/agents/INSTRUCTIONS.md` の「シークレット」の例外と `pjp-secrets`。わけと守りは dotfiles-private の
`docs/adr/112_notion_api_token_local_*`）。

`~/dotfiles/setup --update` の手順 6.6.1（`bootstrap-notion-tokens.sh`）が、宣言のあるプロファイルごとに `~/.config/pjp/env` を値を
出さずに見て、次のときに `!!` で知らせる（止めない。[警告のまとめ](#途中の警告のまとめ)に `[bootstrap-notion-tokens]` で出る）:

- 変数の行が無い（ファイルが無いときも）。行は、頭が `<var>=` で、`=` の後ろが空でない行（行の末尾の CR は値に数えない。`#` で
  始まる行・頭に空白のある行はローダも読まないので数えない）。入れ方（`pjp notion-profile set-token <名前>`）と、`item` があれば
  その参照を添える
- ファイルの権限が 600 より広い（rwx の 9 桁のうち 600 の外の桁がある。644・640・700 など。400 のように狭いものは知らせない。
  symlink なら指す先）。group と other の権限は手順 6.6 が先に外すので、ふだん残るのは外せなかったときと持ち主の実行の桁
- 状態ファイルが無い（この宣言を持つ世代へまだ switch していない）・形が違う・jq が無い・`~/.config/pjp/env` が普通のファイルで
  ない・読めない（確かめずに飛ばす）

行は awk が数え、件数だけを受け取る（値をシェルの変数に入れない・出さない。長さも）。ファイルは書き換えない（group と other の
権限を外すのは手順 6.6、値を入れるのは `set-token`）。宣言のあるホストの token を定期に点検して回す棚卸しは、claude-skills の
skill が受け持つ（`pjp-periodic` の一覧）。回した後も、手順 6.6 が欄を書き直したときの前の版 `env.bak`（600）に古い値の写しが
しばらく残る（回す手順で古い token を無効にするので、無効な値の写しになる）。

#### 確認

宛先は cwd の repo で決まるので、`show` と `check` は確かめたい repo の中で打つ
（別の場所からは `--cwd <repo のディレクトリ>` を付ける。repo の外ではこのマシンの既定で決まる）。

```sh
cat ~/.local/state/dotfiles/notion.json
~/.claude/skills/pjp-notion-profile/scripts/notion-profile.sh show    # 解決後の値と、どの規則で決まったか
~/.claude/skills/pjp-notion-profile/scripts/notion-profile.sh check   # ntn の workspace と合うか
cat ~/.local/state/dotfiles/notion-tokens.json                       # API キーの宣言 (値は入っていない)
~/dotfiles/setup --steps bootstrap-notion-tokens                      # 宣言した API キーの行と権限を、値を出さずに確かめる
```

経緯は [ADR 011](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/011_claude_notion_profile_20260929T155545JST/README.md)（プロファイル）と [ADR 014](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/014_claude_notion_routes_20261010T014639JST/README.md)（repo ごとに決める）。
API キーの宣言と、値をローカルに置く例外は dotfiles-private の `docs/adr/112_notion_api_token_local_*`。

### 重い処理の資源の上限を host ごとに決める

重い処理（数分以上 CPU を使い切るか、GB 単位でメモリを取る処理。動画の書き出し・エンコード、コマや画像をまとめて読む処理、
whisper などの推論、重い処理を並べて流すとき）は、`agent-skills-private` の skill `pjp-heavy-jobs` の `scripts/limit.sh` で包んで流す。
limit.sh は包んだコマンドを systemd の user slice `pjp-heavy.slice` に入れ、slice に CPU とメモリの上限を付ける。上限は slice の
中の合計に効くので、別々の会話（hc の端末ごとの会話とその subagent）が同時に重い処理を流しても、合わせて上限の内に収まる。
どれを包むかはその skill の `SKILL.md` が決める（動画の雛形の `render-all.sh` などは自分で包む）。縛るのは包んだ処理だけ。

上限の割合は host option **`dotfiles.agents.heavyJobs.limitPercent`**（整数 1〜100、既定 70。旧 `dotfiles.claude.heavyJobs.limitPercent` も後方互換エイリアスあり）で決める。home-manager が値を
`~/.local/state/dotfiles/heavy-jobs.json`（`{"limitPercent":70}`）に置き、limit.sh が包むたびに読む
（[ADR 043](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/043_claude_heavy_jobs_limit_host_option_20261107T222147JST/README.md)）。

| 縛るもの | 上限 |
| --- | --- |
| CPU | `CPUQuota` = 割合 × `nproc`（systemd は CPU 1 つを 100% と数える）。WSL の `nproc` は、既定では Windows の論理 CPU の全部 |
| メモリ | `MemoryMax=<割合>%`（kernel から見えるメモリに対して）。WSL では VM のメモリに対してで、VM のメモリは既定で Windows の半分ほど（40 なら PC 全体の約 20%） |
| swap | 使わせない（`MemorySwapMax=0`） |

#### 値の置き場

dotfiles-private に登録したファイルか、`~/dotfiles/flake.nix` に足したホストの `mkHome` に書く。書かなければ 70。

```nix
agents = {
  heavyJobs.limitPercent = 40;  # 重い処理に使わせるのを、マシン全体の 40% までにする
};
```

#### 反映と確認

反映は `home-manager switch`（`~/dotfiles/setup --update` でもよい）。上限は、次に包むときに limit.sh が付け直す
（`systemctl --user set-property --runtime`。再起動で消えるが、包むたびに付ける）。skill の link
（`~/.claude/skills/pjp-heavy-jobs`）は、`setup --update` の手順 `bootstrap-claude-skills` が張る。

- ファイルが無い・読めないマシン（この option より前の dotfiles など）では、limit.sh は 70 で縛る
- `claude-skills` を取れないマシンには limit.sh が無いので、上限は付かない
- cgroup v2 の `cpu`・`memory` が systemd の user manager に委譲されていないマシンでは、その分の上限は付かない
  （limit.sh が警告を 1 行出し、CPU は `nice` で流す）。systemd 251 以前（Ubuntu 22.04 の 249 など）の user manager は
  `memory` だけを委譲する

```sh
cat ~/.local/state/dotfiles/heavy-jobs.json   # {"limitPercent":70}
stat -fc %T /sys/fs/cgroup                            # cgroup2fs なら cgroup v2
cat /sys/fs/cgroup/user.slice/user-$(id -u).slice/user@$(id -u).service/cgroup.controllers   # cpu と memory があれば両方に効く
systemctl --user show pjp-heavy.slice -p CPUQuotaPerSecUSec -p MemoryMax   # 包んで流した後に、付いた上限
```

### Claude Code のアカウントを分ける (claude-personal / claude-work)

ログインするアカウントを明示したいときだけ、素の `claude` の代わりに次を使う。
**分かれるのはログインだけ**で、CLAUDE.md・skill・フック・設定・履歴と memory は
素の `claude` と同じものが効く。素の `claude` と `~/.claude` は今まで通り。
Windows の Claude Code (herdr-app のハブなど) では、Windows の runner の手順 `claude-accounts` が同じ形のものを用意する
(`win/README.md` の「[claude-personal・claude-work](../win/README.md#claude-personalclaude-work)」)。

| コマンド | 使う config dir | ログイン |
| --- | --- | --- |
| `claude` | `~/.claude`（今まで通り） | 今まで通り。ホストの宣言 `dotfiles.claude.tokens.default` のあるホストは `claude setup-token` の token（[後述](#素の-claude-を-token-で起こす-default)） |
| `claude-personal` | `~/.claude-personal` | 個人のアカウント（初回に `/login`）。ホストの宣言 `dotfiles.claude.tokens.personal` のあるホストは `claude setup-token` の token（[後述](#既定のアカウントを-token-で起こす-personalwork)） |
| `claude-work` | `~/.claude-work` | 会社のアカウント（初回に `/login`）。ホストの宣言 `dotfiles.claude.tokens.work` のあるホストは token（同じ） |
| `claude-<名前>`（`claude-account add` で足したもの） | `~/.claude-<名前>` | subscription は初回に `/login`。token は `claude setup-token` の token（[後述](#token-のアカウント)） |

どれも `ANTHROPIC_API_KEY`・`CLAUDE_CODE_OAUTH_TOKEN`・`ANTHROPIC_AUTH_TOKEN`（`/login` の
資格情報より優先される env）を外し、`CLAUDE_CONFIG_DIR` をその dir にして `claude` を exec する
（token のアカウントは、外したあとに token を入れる）。`home/modules/claude.nix` が入れる `pkgs/claude-account` の
1 本の script で、呼ばれた名前で振り分ける（`claude-account` は管理のコマンド、`claude-<名前>` は launcher）。PATH にあり、
bash / fish のどちらからも、シェルを通さない起動元（hc exec など）からも呼べる（`claude` が PATH に無ければ
home-manager の profile（`~/.nix-profile/bin/claude`・`~/.local/state/nix/profiles/profile/bin/claude`）を見る）。既定の personal・work はどのマシンにもある（package の中の link。ホストの宣言で token のアカウントにできる）。

#### 初めての画面を省く (hasCompletedOnboarding)

launcher（`claude-<名前>`）と素の claude の wrapper は、claude を起こす前に、そのアカウントの `.claude.json` に初めての画面
（色の選択・注意書き）を済ませた印 `hasCompletedOnboarding` を入れる。`.claude.json` はアカウント × マシンごとの実体で、印が無いと、
そのアカウントをそのマシンで初めて起こしたときに、共有の `settings.json` に `theme` があっても色の選択から聞かれて止まる
（hc の子を新しいマシンで立てたときなど）。

| 起こし方 | 印を入れるか | `.claude.json` の場所 |
| --- | --- | --- |
| token のアカウントの `claude-<名前>` | 入れる | `~/.claude-<名前>/.claude.json` |
| subscription の `claude-<名前>` | `/login` の資格情報（`.credentials.json`）があるときだけ | 同じ |
| 素の claude の wrapper（宣言 `dotfiles.claude.tokens.default` のあるホスト）で token で起こす | 入れる | `~/.claude.json`（`~/.claude/` の中ではない） |
| `CLAUDE_CONFIG_DIR` を付けた素の claude（T3 Code・bootstrap など）・wrapper の無いホストの素の claude | 入れない（launcher を通らない） | ― |

- 印が `true` なら何も書かない（起こすたびに読むだけ）。無ければ印だけの JSON を作り、あれば印を `true` にしてほかのキーと順を残す。
  `lastOnboardingVersion` は入れない（印だけで色の選択と注意書きは出ない。Claude Code 2.1.346 で確かめた）
- ログインしていない subscription のアカウントには入れない。印はオンボーディングのログインの段も飛ばし、案内のログインが出ずに
  「Not logged in · run /login」の入力欄に落ちるため（今までどおり、色の選択とログインを案内させる）。macOS のログインは Keychain にあって
  見えないので、macOS の subscription のアカウントにも入れない
- 動いている会話も `.claude.json` を書き直すので、同じ dir の一時ファイルに書いてから入れ替える。入れ替える直前に元が変わっていれば
  入れ替えずに読み直す。JSON の object として読めない・リンク・ファイルでない・書けないときは触らず、1 行知らせて起こす（起動は止めない）
- フォルダの信頼の確認（`Accessing workspace` の画面）は印と別で、フォルダごと・アカウントごとに出る（この印では省かない）
- Windows の launcher（`claude-<名前>.exe`）も同じ振る舞い（`win/README.md` の「[claude-personal・claude-work](../win/README.md#claude-personalclaude-work)」）。
  Linux と Windows の実装は、同じ見本 `nix/tests/fixtures/claude-onboarding/cases.json` どおりに振る舞う（どちらの試験もこの見本で確かめる）

#### アカウントを足す (claude-account)

既定の personal・work のほかのアカウント（別のアカウント・臨時の token のアカウント）は、`claude-account` で足す・消す。

```sh
claude-account add token1 --mode token         # 登録・launcher・~/.claude-token1 を作り、token の置き方を出す
claude-account set-token token1                # token を見えない入力で入れる (パイプなら 1 行)
claude-account add sub2 --mode subscription    # /login で入るアカウント (claude-sub2 を起こして /login)
claude-account list                            # 既定と登録のアカウントと、その状態
claude-account check token1                    # 0 = 使える (stdout に 1 行) / 1 = 用意が無い (stderr に手) / 2 = 知らない名前
claude-account check default                   # 素の claude (~/.claude) の用意 (宣言のあるホストは token、無ければ /login の資格情報)
claude-account remove token1 [--purge]         # 登録と launcher を消す (--purge なら ~/.claude-token1 と token のファイルも)
claude-account audit                           # token の置き場の宣言と、このホストの token・入れた時刻を値を見ずに並べる (後述)
claude-account help token [token1]             # token をこのマシンとほかのマシンに置く手順
```

- 登録は**マシンごと**（`~/.config/claude-accounts/accounts.json`）。子を立てる Linux のマシンなどで使うなら、そのマシンの端末で
  add と set-token を打つ（`claude-account help token <名前>` が手順と、claude-account の無い古いマシンで同じ形のファイルを置く 1 行を出す）
- add は、launcher `~/.local/bin/claude-<名前>` を profile の bin の `claude-account` への link にし（home-manager の package は後から
  足せないため。`~/.local/bin` は `home.sessionPath` で PATH にあり、link の先は世代を切り替えても変わらない）、package に写した
  `bootstrap-claude-accounts.sh` を `--account <名前>` で流して `~/.claude-<名前>` を既定と同じ形にする
- setup（`bootstrap-claude-accounts`）は、既定に加えて登録のアカウントの dir も保つ。launcher の link が消えていれば知らせる
  （add の打ち直しで張る）
- `check` は値を出さず、op を呼ばない（ファイルの有る無し・形・権限と、dir・link・`.credentials.json` の有る無しだけを見る）。
  子を立てる前の確かめに使う（claude-skills の pjp child）。op の参照のアカウントは 0 で「token (1Password・起動のときに承認が要る)」と
  出す（起こすたびに 1Password の承認が出るので、子は起動の直後にその画面で止まって見えうる）。知らない名前の 2 は足す手（add）を出す
- `remove` は `~/.claude-<名前>`（ログイン・履歴）と token のファイルを残す。`--purge` は両方を消すが、中のリンクは辿らない
  （`~/.claude` の中身は消えない）。登録から外したあとでも `--purge` で消せる
- 名前の規則は既定と同じ（英小文字・数字で始まり、英小文字・数字・`-`・`_`）で、32 字まで。`account`・`selector`（`claude-selector` と
  取り合う）・`default`（素の claude の名前）・既定の名前・`sk-ant-` で
  始まるもの（token の頭）は使えない。規則に合わない文字列は文に出さない（token を名前の所に渡しても、画面に出さない）
- `set-token` は token を書いたあと、入れた時刻（日本時間・秒まで）を `~/.local/state/claude-accounts/tokens.json` に控える（値は置かない。
  `remove --purge` は控えからも外す）。棚卸し（`audit`）が入れてからの日数を出すのに使う

#### token のアカウント

`claude-account add <名前> --mode token` で足したアカウントは、`claude setup-token` の token（1 年有効の OAuth token）を
`CLAUDE_CODE_OAUTH_TOKEN` で渡して動く（`/login` のアカウントの週の上限で止まったときに、別のアカウントで続けるなど）。

| token のファイル `~/.config/claude-accounts/<名前>.env` の値 | 読み方 |
| --- | --- |
| token そのもの（`claude-account set-token` が書く。権限 600） | そのまま渡す（既定。起こすときに確認は出ない）。権限が 600 より緩い・持ち主が自分でないなら起こさない |
| `op://…`（1Password の参照） | 起こすたびに `pjp-op-env` で 1Password から読む（WSL では op-reason の理由の窓が出る） |

- 中身は `CLAUDE_CODE_OAUTH_TOKEN=<値>` の 1 行と、`#` のコメント・空行だけ（`export `・引用符・BOM・CRLF は読む）。ほかの名前の行は
  止める（op の道で `pjp-op-env` がファイルの全部の行を env に入れ、`ANTHROPIC_API_KEY` などが紛れると token より先に効くため）
- token が無い・置き方が違うと、claude を起こさずに置き方（setup-token → set-token、op の参照の形）を出して止まる。token のファイルが
  リンクなら読まない（実体のファイルにする）。引用符の中の前後の空白は値の一部（`" op://…"` は参照でも token の形でもない）
- op の道は、1Password から読んだ値を確かめてから claude を起こす（空・空白入りなら 70 で止まる。pjp-op-env の後ろの段が env の値だけを
  見る）
- **シークレットの決まりの例外**: token の値をファイルに置くのはユーザーの決定（2026-11-19）。値を入れるのはユーザーだけ
  （`set-token` の見えない入力）で、Claude は読まない・書かない・出さない（有る無しと権限だけを見る）。元の token は 1Password にも置く。
  わけと守り・漏れたときは dotfiles-private の ADR 082（`docs/adr/082_claude_token_accounts_*`）
- 漏れたとき: claude.ai の設定（`claude.ai/settings/claude-code` の Revoke Access。公式の文書には無い手順で、無ければすべての端末から
  サインアウト）で取り消し、`claude setup-token` で出し直して `set-token` で入れ直す
- token の会話の注意
  - Remote Control と claude.ai の connector は使えない（推論だけ。手元の MCP は使える）
  - `claude auth status` は `authMethod: "oauth_token"` を出し、メールは出さない（token が正しいかは確かめない）
  - 会話で `/login` すると、その会話だけ新しいログインに替わり、ログインは `~/.claude-<名前>` に残る（次に起こすと token に戻る。
    `~/.claude` のログインには触らない）
  - Claude Code（2.1.327 で確かめた）は token を Bash・hook・MCP の process に渡さない。版が変わっても漏らさないよう、会話で
    `env`・`printenv` を出さない。会話の中の素の `claude` は `CLAUDE_CONFIG_DIR` だけを受け継ぎ、token の無い claude になる
    （素の claude の wrapper も、`CLAUDE_CONFIG_DIR` のある起こし方には手を出さない）
  - 共有の `settings.json` の `apiKeyHelper`・env の `ANTHROPIC_API_KEY`・`ANTHROPIC_AUTH_TOKEN` は token より先に効く（今は無い）

#### `~/.claude-<名前>/` の中身

`bootstrap-claude-accounts.sh` が用意する（冪等。更新時も毎回走る）。

| もの | 扱い |
| --- | --- |
| `CLAUDE.md`・`settings.json`・`projects` | `~/.claude` への 1 段の symlink（共有） |
| `skills/` | 実体の dir。`~/.claude/skills/` の中の **symlink と、実体でも `pjp-*` のもの**を同名のリンクで写す |
| `agents/`・`commands/`・`rules/` | 実体の dir。`~/.claude/<種類>/` の中身を同名のリンクで写す（`synced` を除く。`rules/` の rule はリンクのリンクになるが、2 段の symlink の rule も `paths` 付きで読まれる） |
| `plugins/` | 実体。`settings.json` の `enabledPlugins` のうち未導入のものを入れる（版は上げない） |
| `.credentials.json`・`.claude.json` など | 実体。`/login` と起動のときに Claude Code が作る（`.claude.json` には、launcher が起こす前に初めての画面を済ませた印を入れることがある。[前述](#初めての画面を省く-hascompletedonboarding)） |

- `hooks/` と `statusline-command.sh` は置かない。`settings.json` が `~/.claude/…` の
  絶対パスで登録しているので、それだけで効く
- `skills/` を丸ごと共有しないのは、`synced/` にアカウントごとの配信 skill が入るため
  （古い版の Claude Code は `pdf/` などを直下に実体で置く）。Nix と claude-skills が置くものは
  symlink、自作の試作は命名規約どおり `pjp-*` なので、その 2 つだけを写す
- `plugins/` を共有しないのは、別の config dir から symlink 越しに使うと cache に
  `unknown` 版のコピーができるため。plugin は `~/.claude` 自身にも揃える（薄い dir で
  入れた plugin も共有の `enabledPlugins` に載るため）。外した plugin は消さない
- marketplace を足すと、Claude Code がリンク越しに共有の `settings.json` の
  `extraKnownMarketplaces` へ 1 項目書く
- リンクを `home.file` で張らないのは、store を経由する 2 段のリンクになり、Claude Code が
  `settings.json` に書けなくなるため（readlink を 1 回しか辿らない）
- 薄い dir か `skills/` などが `~/.claude` へのリンクになっている（または `~/.claude` が
  薄い dir へのリンクになっている）と、張ったリンクが自分自身を指して `~/.claude` を壊すので、
  そのアカウント・その種類は飛ばして警告する
- 既定のアカウントの一覧は `claude.nix` の `accounts` にだけある。`switch` がそこから
  `~/.local/state/dotfiles/claude-accounts.json`（`["personal","work"]`）を置き、
  script はそれと、`claude-account` の登録（`~/.config/claude-accounts/accounts.json`）を読む

#### 使い始める

```sh
~/dotfiles/setup --update                   # switch + bootstrap
ls -l ~/.claude-personal ~/.claude-work     # CLAUDE.md / settings.json / projects がリンク

claude-personal                             # 初回は /login で個人のアカウント
claude-work                                 # 初回は /login で会社のアカウント
claude-account list                         # 既定と登録のアカウントと、その状態
```

どのアカウントで動いているかは各セッションの `/status` で確かめる。
`~/.claude` には触らないので、動いているセッションはそのままでよい。

#### 既に `~/.claude-<名前>` があるとき

`CLAUDE_CONFIG_DIR=~/.claude-work claude` のように先に起動していると、Claude Code が
`settings.json` や `projects/` を実体で作っている。bootstrap は実体を上書きしないので
（`!!` で知らせる）、コマンドも「実ファイルです」と言って起動しない。片付けてから流し直す。

```sh
jq -S . ~/.claude-work/settings.json       # 残したい設定は ~/.claude/settings.json へ移す
rm ~/.claude-work/settings.json

# projects/ は ~/.claude/projects へ寄せる (同じ名前のファイルは上書きしない)
cp -Rpn ~/.claude-work/projects/. ~/.claude/projects/ && rm -rf ~/.claude-work/projects

~/dotfiles/setup --steps bootstrap-claude-accounts
```

`~/.claude-personal` なら dir を読み替える（bash でも fish でもそのまま打てる形にしてある）。
ログイン（`.credentials.json`・`.claude.json`）と `plugins/` はそのまま残してよいので、
`/login` し直す必要は無い。

#### 注意

- **bootstrap より先に起動しない。** コマンドは `settings.json` がリンクになっていなければ
  止まって手順を案内する。Claude Code に空の dir を作らせないため
- アカウントごとに分かれるもの: `.claude.json`（リポジトリごとの「信頼する」の確認・
  MCP サーバーの設定・初めての画面を済ませた印）、↑ キーの入力履歴（`history.jsonl`）、巻き戻し（`file-history/`）、
  `plugins/`（容量は dir の数だけ要る）、`skills/synced/`
- 薄い dir の中で作ったもの（`/agents` で作った agent、`~/.claude-<名前>/skills/` に置いた
  試作）はその dir にしか無い。どれでも使いたいものは `~/.claude` 側に置く（skill は `pjp-*`）
- 共有の `settings.json` にある設定（`apiKeyHelper` や `model` など）はどのアカウントにも効く
- `~/.claude` に skill を足した・消したあと、薄い dir が追従するのは次の `setup --update`
  （または `--steps bootstrap-claude-accounts`）から
- marketplace の clone は SSH なので、初回は dir ごとに 1Password の承認が出ることがある
- `claude-work` のセッションの中（Bash ツールなど）で素の `claude` を打つと
  `CLAUDE_CONFIG_DIR` が引き継がれて work で起動する（`bootstrap-claude-plugins.sh` は
  これを外してから `~/.claude` へ入れる）

経緯と、採らなかった案（`~/.claude` をリンクにする、3 つの dir に一式を配る、など）は
[ADR 009](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/009_claude_account_config_dirs_20260927T161411JST/README.md)。

### claude の token の置き場を宣言する (dotfiles.claude.tokens)

`claude setup-token` の token（1 年有効）を、どのホストのどのアカウント（と素の `claude`）に置いたかを、ホストの設定に宣言する。値は書かない。
宣言は、素の `claude` を token で起こすスイッチ（`default`）・既定のアカウントを token のアカウントにするスイッチ（`personal`・`work`）と、
月ごとの棚卸し（`claude-account audit`）の元になる。設計は dotfiles-private の ADR 123（`docs/adr/123_claude_token_watch_*`）と
ADR 136（`docs/adr/136_default_account_token_*`。既定のアカウント）。Windows のホストは dotfiles-private の `win/hosts/` の toml に同じ形で書く
（`win/README.md` の「[claude の token の置き場の宣言 ([claude.tokens])](../win/README.md#claude-の-token-の置き場の宣言-claudetokens)」）。

```nix
# dotfiles-private の nix/hosts/<user>@<hostname>.nix の mkHome の引数
claude.tokens = {
  default = { };               # 素の claude (~/.claude) が token で起きる
  personal = { };              # 既定のアカウント claude-personal が token で起きる
  "alt" = {                     # claude-account add alt --mode token で足したアカウント
    label = "alt";              # token の呼び名 (同じ token を置いたホスト・アカウントで同じにする。書かなければアカウントの名前)
    item = null;               # 元の token を置いた 1Password の欄までの参照 (op://<vault>/<項目>/<欄>。値ではない。分かるまで null)
  };
};
```

- キーはアカウントの名前（claude-account の名前と同じ形）。`default` は素の `claude`、既定の名前（`personal`・`work`）はその既定のアカウント
  （[後述](#既定のアカウントを-token-で起こす-personalwork)）。ほかの名前は `claude-account add <名前> --mode token` で足したアカウントで、
  宣言はアカウントを作らない（作るのは add か `pjp token-push` の本番）
- switch が `~/.local/state/dotfiles/claude-tokens.json`（`{"accounts":{"alt":{"item":null,"label":"alt"}}}`。宣言が無くても
  `{"accounts":{}}`）を置く（`claude.enable` のホスト）。中身の形と評価の止め方は `lib/claude-tokens.nix`
- 名前・`label`・`item` の形が違うと評価で止まる。止めるときの文には書いた字を出さない（token の値を書いてしまったときに、端末や CI の
  ログへ出ないように。名前は数だけ、`label`・`item` は宣言の名前だけを出す）
- token の値は各ホストの `~/.config/claude-accounts/<名前>.env` に、ユーザーが自分の端末で `claude-account set-token <名前>` で入れる
  （Claude は打たない。シークレットの決まりの例外は [token のアカウント](#token-のアカウント) と同じ）

### GitHub の token の置き場を宣言する (dotfiles.github.tokens)

1Password に置いた GitHub の Classic PAT 等を `pjp token-push` で各マシンへ配布するため、どのホストのどの GitHub ホスト名に
どのアカウントの token を置くかをホストの設定に宣言する。値（token）は書かない。Windows のホストは dotfiles-private の
`win/hosts/` の toml に同じ形で書く（`win/README.md` の「[GitHub の token の置き場の宣言 ([github.tokens])](../win/README.md#github-の-token-の置き場の宣言-githubtokens)」）。

```nix
# dotfiles-private の nix/hosts/<user>@<hostname>.nix の mkHome の引数
github.tokens = {
  "github.com" = {
    account = "bot-user";                               # GitHub ユーザー名 (必須)
    label = "bot-user";                                 # token の呼び名 (省略時は account を小文字化した値)
    item = "op://<vault の ID>/<項目の ID>/<欄の ID>";  # 元の token の 1Password の参照 (欄まで。値ではない。省略時は null)
  };
};
```

- キーは GitHub ホスト名（英小文字・数字で始まり英小文字・数字で終わる、英小文字・数字・`.`・`-` のみ 1〜64 字、token の接頭辞は拒否）
- `account` は必須（GitHub ユーザー名形式 `^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$`、token の接頭辞は拒否）
- `label` は任意（英小文字・数字で始まり英小文字・数字・`.`・`-`・`_` のみ 1〜64 字、token の接頭辞は拒否。省略時は `account` を小文字化した値）
- `item` は任意（欄まで書いた `op://<vault>/<項目>/<欄>` または `op://<vault>/<項目>/<セクション>/<欄>`。省略時は `null`）
- `home/modules/github.nix` が全ホスト（`minimum` を含む）へ `~/.local/state/dotfiles/github-tokens.json`（宣言が無くても `{"hosts":{}}`）を書き出す。中身の形と評価の止め方は `lib/github-tokens.nix`
- `claude.tokens` と同じく option の型は `anything` にして assertions だけで検証し、エラー文に書いた字を出さない（生の token を誤記しても端末や CI のログへ出さない）

#### 素の claude を token で起こす (default)

`default` を宣言したホスト（ブラウザが無く `/login` できない VM など）では、素の `claude` が `~/.config/claude-accounts/default.env` の
token で起きる。`~/.claude` のまま（`CLAUDE_CONFIG_DIR` は付けない）で、履歴・memory・設定はほかのマシンの素の `claude` と同じ形。

- `home/modules/claude.nix` が、claude-account の script を `~/.local/share/claude-account/bin/claude`（wrapper）として置き、その dir を
  - login の環境の PATH の頭（`home.sessionPath` の先頭。hc の core・`hc exec`・子を立てる pjp child の `command -v claude` が引く）
  - 対話のシェル（fish・bash）の PATH の頭（`mise activate` が道具の置き場所を前に足すので、その後に置き直す。mise の
    `activate_aggressive` は既定の false で、activate の後に前へ足した dir は前に残る）
  に足す。package の中（profile の bin）に置かないのは、本物の claude の package（`nix/pkgs/claude-code`）とぶつかり、対話のシェルでは
  `mise activate` が前に足す dir より後ろになるため
- wrapper は、`CLAUDE_CONFIG_DIR` を付けずに起こされたら token を渡し（受け継いだ `ANTHROPIC_API_KEY`・`ANTHROPIC_AUTH_TOKEN`・
  `CLAUDE_CODE_OAUTH_TOKEN` は外す）、本物の claude（PATH の claude のうち wrapper でない最初のもの。無ければ home-manager の profile の claude）を
  起こす。`CLAUDE_CONFIG_DIR` を付けて起こされたら（`claude-<名前>` の launcher・T3 Code・bootstrap）、何もせずに本物の claude を起こす。
  `claude-<名前>` の launcher と bootstrap の plugin の手順は、wrapper を飛ばして本物の claude を引く
- token が無い・形が違う・権限が緩いと、claude を起こさずに置き方を出して止まる（`claude --version` も止まる。token を使わずに本物の
  claude を起こすなら `type -a claude` の 2 つ目（wrapper の後ろの、home-manager が入れた本物の claude）のパスを直に打つ）。読み方（ローカル・`op://`）は token のアカウントと同じ
- `claude-account check default` は token のファイルと wrapper の有る無しを見る（宣言の無いホストは `~/.claude/.credentials.json`）。
  `claude-account set-token default` は宣言のあるホストでだけ打てる。`add`・`remove` に `default` は使えない
- 宣言して switch した後は、立っている hc の core を login の環境で立て直す（core は PATH を立てたときに 1 回だけ読むので、立て直すまで
  hc の子と pjp child が wrapper を引かない。[hc の core の env と hc の子の PATH](#hc-の-core-の-env-と-hc-の子の-path)）
- 会話の Bash の中の素の `claude` も wrapper を通り、token のファイルを読んで起きる（`claude-<名前>` の会話の中では `CLAUDE_CONFIG_DIR`
  を受け継ぐので、今までどおり token の無い claude）

使い始める（宣言して switch した後、そのホストの端末で。token はブラウザのある端末で `claude setup-token` を打って出す）:

```sh
claude-account set-token default      # 見えない入力で token を貼る (1Password から移すなら op read '<参照>' | claude-account set-token default)
claude-account check default          # 0 なら使える (値は出さない)
claude                                # token で起きる
```

#### 既定のアカウントを token で起こす (personal・work)

既定のアカウント（`personal`・`work`）の名前を宣言したホスト（ブラウザが無く `/login` できない VM など）では、そのアカウントが token の
アカウントになる。`claude-<名前>` が `~/.config/claude-accounts/<名前>.env` の token で起き（読み方は [token のアカウント](#token-のアカウント)
と同じ。ローカル・`op://`）、`~/.claude-<名前>` は今までどおり dotfiles が作る（`claude-account add` は要らない・打っても断る）。宣言の無い
ホストの既定のアカウントは今までどおり subscription（`/login`）。

- `home/modules/claude.nix` が、宣言のある既定のアカウントを claude-account の package に `tokenDefaults` として渡す。launcher・`list`
  （種類の列が `token`）・`check`・`set-token`・`audit` が、そのアカウントを token のアカウントとして扱う。`pjp token-push` は `list` の種類で
  流すかを決めるので、宣言に `item` があればそのまま流せる
- token が無い・形が違う・権限が緩いと、`claude-<名前>` は claude を起こさずに置き方を出して止まる（`/login` に黙って落とさない）
- `remove` で既定のアカウントは消せない。token をやめるなら宣言を外して switch し、`~/.config/claude-accounts/<名前>.env` を消す
- T3 Code を入れるホストの `t3`（T3 Code の Claude のアカウント）は宣言できない（評価で止まる）。T3 Code は `claude-t3` の launcher を
  通らずに `~/.claude-t3` で Claude を起こすので、token が届かない
- Windows の既定のアカウントも同じ決まり（ホストの値に `[claude.tokens.<名前>]` を書いて `dotfiles apply`。launcher と `claude-account` が
  手順 `claude-tokens` の書く `claude-tokens.json` を使うたびに読む。[`win/README.md`「既定のアカウントを token で起こす」](../win/README.md#既定のアカウントを-token-で起こす-personalwork)）
- 前に `/login` していたアカウントを宣言で token にしても、`~/.claude-<名前>/.credentials.json` は残る。token（`CLAUDE_CODE_OAUTH_TOKEN`）は
  `/login` の資格情報より先に効く

使い始める（宣言して switch した後、そのホストの端末で。token はブラウザのある端末で、そのアカウントの Claude のアカウントで
`claude setup-token` を打って出す）:

```sh
claude-account list                   # personal の種類が token
claude-account set-token personal     # 見えない入力で token を貼る (宣言に item があれば、Windows のハブで pjp token-push --host <このホストの machine> --label <呼び名> でも入る)
claude-account check personal         # 0 なら使える (値は出さない)
claude-personal                       # token で起きる
```

#### 棚卸し (claude-account audit)

宣言と、このホストの実際の token のアカウント（登録）・token のファイルの有る無しと権限・入れた時刻と経った日数を、値を見ずに並べて
判定を出す。月ごとに流し（claude-skills の棚卸しの skill と定期の一覧）、期限の 1 年の 1 か月より前に気付く。

```text
claude-account audit: example-host (2026-11-28 21:00 JST・入れてから 330 日を超えたら回す)
宣言: ~/.local/state/dotfiles/claude-tokens.json (1 件)
控え: ~/.local/state/claude-accounts/tokens.json (1 件)

| アカウント | 呼び名 | 1Password の参照 | 置き方 | 権限 | 入れた時刻 | 日数 | 判定 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| alt | alt | - | ローカル | 600 | 2026-11-18 21:00 | 10 | ok |
| token1 | - | - | ローカル | 600 | - | - | 宣言漏れ |

- token1: 宣言漏れ — 宣言 (dotfiles.claude.tokens.token1) が無い token の置き場 (回す対象から漏れている。宣言に足すか、要らなければ claude-account remove token1 --purge)
  - 入れた時刻の控えが無い (set-token で入れていない。ファイルの時刻は 2026-11-19 10:12。同じ token を set-token で入れ直せば控えができる)

呼び名が同じ行は、ほかのホストの同じ呼び名の行とも同じ token。回すときは、その全部のホストで貼り直す。
判定: ok 1・回す 0・入れる 0・直す 0・宣言漏れ 1
```

| 判定 | わけ |
| --- | --- |
| ok | 宣言どおりに入っていて、入れてから 330 日以内 |
| 回す | 入れてから 330 日を超えた・入れた時刻の控えが無い（set-token を通らずに置いた token。同じ token を set-token で入れ直せば控えができる） |
| 入れる | 宣言はあるが、登録が無い・token のファイルが無い・空 |
| 直す | token のファイルの形が違う・権限が 600 より緩い・持ち主が違う・宣言は token なのに subscription で登録している・素の claude の wrapper が無い・既定のアカウントを宣言した後に switch していない |
| 宣言漏れ | 宣言の無い token のアカウント・token のファイル（回す対象から漏れている。宣言に足すか、要らなければ消す。既定のアカウントの token のファイルは `remove` でなくファイルを消す） |

- 終了コード: 0 = 手を入れるものが無い / 1 = ある / 2 = 宣言・登録・控えを読めない（stderr に 1 行）
- 並べるのは、宣言・登録の token のアカウント・`~/.config/claude-accounts/*.env`・（宣言のあるホストの）`default` の和。subscription の
  アカウントは並べない。値・token の長さは出さない（ファイルの形と権限と時刻だけを見る。op も呼ばない）
- 同じ token（呼び名が同じ）をこのホストの 2 つのアカウントに置いていれば、その組も出す。ほかのホストとの突き合わせは、ホストごとの出力を
  並べて呼び名で見る（棚卸しの skill）
- 330 日（11 か月）は、月ごとの棚卸しで期限（1 年）の前に回せる線（棚卸しの間が 1 か月あいても、期限の前に「回す」が出る）
- 入れた時刻は「このホストに `set-token` で入れた時刻」で、token を出した時刻ではない。同じ token をほかのホストや作り直した machine に
  貼り直すと、そのホストの数え始めは貼り直した時になる。出してから日が経った token を貼り直したら、同じ呼び名のほかのホストの行の
  一番古い時刻か、1Password の項目の日付で数え、期限が近ければ貼り直さずに回す（ホストをまたいで並べる棚卸しの skill は、呼び名ごとに
  一番古い時刻で見る）
- 回す手順: `claude setup-token` で新しい token を出し、1Password の同じ欄の値を替え、同じ呼び名の全部のホストで
  `claude-account set-token <名前>` を打ち、棚卸しを流し直す。古い token を 1 本ずつ取り消す手順は公式の文書に無い（ADR 123 の未決事項）

### コマンドと option を矢印キーで選んで起こす (agent-selector)

単一バイナリ `agent-selector`（実体は `nix/pkgs/agent-selector/`。Rust。`claude.enable`・`agy.enable`・`codex.enable` のいずれかが on のホストの PATH に `modules/agent-selector.nix` が入れる）は、組み立てるコマンド行をいつも見せ、その項目（コマンド / アカウントと option）を矢印キーで選んで Claude Code (`claude`)・Antigravity CLI (`agy`)・Codex CLI (`codex`) を起こす。
Windows の PowerShell にも同じ短縮形・別名があり、CI が配った Release (無ければ cargo) から runner が置く（`win/README.md` の「[agent-selector (c / cs / a / x)](../win/README.md#agent-selector-c--cs--a--x)」）。
設計は dotfiles-private の ADR 132（`docs/adr/132_agent_selector_*`）。前身は ADR 087・116・131。effort・model の既定を値にしたのは ADR 143（`docs/adr/143_*`）。選んだ行を shell の history に入れるのは ADR 137（下の「history に入れる」）。サブコマンド省略時のエージェント選択モード・`--prompt`・`--yes`・初期値上書きオプションは ADR 173（`docs/adr/173_agent_selector_handoff_hub_toml_*`）。

```sh
agent-selector [OPTIONS] [<claude|agy|codex>] [EXTRA_ARGS...]
agent-selector [OPTIONS] -- [EXTRA_ARGS...]
agent-selector  # サブコマンドを省略すると、先頭に「エージェント」項目 (claude / agy / codex) が出る
c               # = agent-selector claude (cs・claude-selector も同じ)
a               # = agent-selector agy (agy-selector も同じ。as は /usr/bin/as と衝突するため作らない)
x               # = agent-selector codex (codex-selector も同じ)
c -c            # サブコマンド (または --) より後ろは一切パースせず、起動コマンドの末尾へそのまま透過する
# 対話の fish・bash では、選んだ行を shell が history に入れてから打つ (上矢印で同じ組を打ち直せる。下の「history に入れる」)
```

```text
agent-selector claude   ←→ / h l 項目   ↑↓ / j k 値   + 引数   Enter 起こす   Esc やめる
$ claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions [--remote-control] [+ args]

  アカウント
> claude           (既定)  ~/.claude
  claude-personal          ~/.claude-personal
  claude-work              ~/.claude-work
```

`effort` と `model` の既定は値を明示して渡す（CLI 側の設定に任せない。dotfiles-private の ADR 143 が ADR 132 の「付けない」を改めた）。claude は `--effort high --model claude-opus-5-6`、codex は `-c model_reasoning_effort="high" -m gpt-6.3-astra`、agy は `--model gemini-4-neon-high` だけ（agy のモデル名が effort を含むので、effort の既定は「付けない」のまま）。「付けない」は各項目の先頭に残り、選ぶと灰色の括弧（`[--effort]` / `[-c model_reasoning_effort]`・`[--model]`）でコマンド行に出る。選択肢のモデルの一覧は、CLI の版を上げたときと、月 1 回の repo skill `pjp-agent-models-check`（`.claude/skills/`）で、各 CLI の一覧と突き合わせる（下の「[モデルの選択肢と既定を直す](#モデルの選択肢と既定を直す)」）。

| エージェント | 既定コマンド行 (初期カーソル) | 項目と主な選択肢 (太字が既定) |
| --- | --- | --- |
| `claude` (`c`・`cs`・`claude-selector`) | `$ claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions [--remote-control] [+ args]` (アカウント) | アカウント (**`claude`** / `claude-<名前>`)・effort (付けない / low・medium・**high**・xhigh・max)・モデル (付けない / **`claude-opus-5-6`** ほか 5 モデル (`claude-sonnet-5-6`・`claude-opus-5-5`・`claude-sonnet-5-5`・`claude-haiku-5-5`・`claude-fable-5-2`) / 手で打つ)・権限 (**`--dangerously-skip-permissions`** / `--permission-mode auto` / 付けない / acceptEdits / plan)・Remote Control (**付けない** / `--remote-control=` / `--remote-control=<名前>`)・追加引数 (**付けない** / 手で打つ) |
| `agy` (`a`・`agy-selector`) | `$ agy-git [--effort] --model gemini-4-neon-high --dangerously-skip-permissions [--remote-control] [+ args]` (effort) | コマンド (**`agy-git`** / `agy`。PATH 不在は disabled)・effort (**付けない** / low〜xhigh)・モデル (付けない (`~/.gemini/antigravity-cli/settings.json` の既定を表示) / **`gemini-4-neon-high`** ほか主要 6 モデル / 手で打つ)・権限 (**`--dangerously-skip-permissions`** / `--mode auto` / 付けない / accept-edits / plan)・Remote Control (**付けない** / `--remote-control`)・追加引数 (**付けない** / 手で打つ) |
| `codex` (`x`・`codex-selector`) | `$ codex-git -c 'model_reasoning_effort="high"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon [--search] [+ args]` (effort) | コマンド (**`codex-git`** / `codex`。PATH 不在は disabled)・effort (付けない (`~/.codex/config.toml` の既定を表示) / `-c model_reasoning_effort="<値>"` (low・medium・**high**・xhigh・max・ultra))・モデル (付けない (`~/.codex/config.toml` の既定を表示) / `-m` **`gpt-6.3-astra`** ほか主要 6 モデル / 手で打つ)・権限 / サンドボックス (**`--dangerously-bypass-approvals-and-sandbox`** / `--approve-for-me` / 付けない / workspace-write / read-only)・デーモン (**`--no-daemon`** / 付けない)・Web 検索 (**付けない** / `--search`)・追加引数 (**付けない** / 手で打つ) |

- キー: ←→（h・l・Tab・Shift+Tab）で項目を移る（端で止まる）、↑↓（k・j・Ctrl+P・Ctrl+N・Home・End）で値を選ぶ（すぐコマンド行に出る）、`+` でどの項目からでも追加引数 (`[+ args]`) の自由入力へ一発で移る、Enter でどの項目からでも今のコマンド行のまま起こす（対話の fish・bash では shell が打つ。selector を直に呼んだとき (script など) は exec で置き換わる）。Esc・Ctrl+C でやめる（終了コード 130）。`agy` と `codex` は初期カーソルが `effort` なので、`↓` で即 effort、`→↓` で即モデル、`←` で `*-git` / 素のコマンドを切り替えられる
- 選んでいる項目はコマンド行の中で反転表示になる（`NO_COLOR` なら色を付けず `{ }` で囲む）。付けない値は灰色の括弧（`[--effort]`・`[--model]`・`[+ args]` 等）で表示し、CLI には渡さない（既定が値の項目でも、「付けない」を選べば括弧に戻る）。サブコマンドまたは `--` の後ろの透過引数は `[+ args]` の直前に、`--prompt <TEXT>` は `[+ args]` の直後に展開して出る。オプション（`--default-agent`・`--prompt`・`-y`/`--yes`・`--account`・`--permission`/`--skip-permissions`/`--no-skip-permissions`・`--effort`・`--model`・`--emit-line <FILE>`・`-h`/`--help`・`-V`/`--version`）はサブコマンドまたは `--` より前のときだけ解釈する
- **エージェント選択モードと初期値上書き・`--prompt`・`--yes`**:
  - `<claude|agy|codex>` を省略して開くと先頭に「エージェント」項目が表示され、上下キーでエージェントを切り替えると後続の項目とコマンド行プレビューがそのエージェントの仕様へ即座に切り替わる（各エージェントで選んだ状態は保持される。初期エージェントは `--default-agent <claude|agy|codex>` で指定でき、未指定時は `claude`）
  - `--prompt <TEXT>` は選択中エージェントに合わせて起動引数の末尾へ初期プロンプトを付与する（`claude` と `codex` は `<TEXT>` で先頭が `-` なら `\n<TEXT>`、`agy` は `-i <TEXT>`。空文字列は終了コード 2）
  - `--account <default|<名前>>`（`claude` のみ。`agy`・`codex` 固定時は `note:` を出して無視）・`--permission <skip|auto|default|accept-edits|plan|workspace-write|read-only>`（別名 `--skip-permissions` / `--no-skip-permissions`）・`--effort <none|low|medium|high|xhigh|max|ultra>`・`--model <none|<モデル名>>`（一覧外は「手で打つ」の確定値）は、TUI の初期カーソル位置と `--yes` の起動値の両方を上書きする（対象エージェント非対応の値は終了コード 2、TUI で非対応エージェントへ切り替えた先はそのエージェントの既定値）
  - `--yes`（`-y`）を付けると TUI を開かず（端末チェックも不要）即座にコマンドを起動する（`--emit-line <FILE>` があれば 1 行を FILE に書いて 0 で終わり、選択コマンドが PATH に見つからなければ終了コード 127）
- 字を打つ値（モデルの「手で打つ」・claude の Remote Control の「名前を付ける」・末尾の追加引数 `[+ args]` の「手で打つ」）は、その行で Enter を押すと入力を開始し、Enter で確定して一覧へ戻り、もう一度 Enter で起こす。プレースホルダ（`<モデル名>`・`<名前>`・`<追加引数>`）のまま Enter を押すと、起こさずにその項目の入力へ移る。追加引数は空白区切り・`'...'` / `"..."` 引用・`\` エスケープのシェル風分割で複数の引数へ分け、空のまま確定すると「付けない」へ戻る
- herdr-app の prefix の mod（`Shift+G`）は画面を挟まず、`agent-selector claude` の既定と同じ引数（`claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions`）で直に `claude` を起こす
- `selector` は claude のアカウント名に使えない（`claude-account add selector` は断る。`claude-selector` の別名と重なるため）
- `--yes` が無く端末でなければ（パイプ・`hc exec` など）何もせずに終了コード 2 で止まる。選ばずに起こすなら `--yes` を付けるか、`claude`・`agy-git`・`codex-git` 等を直に打つ
- **history に入れる**: 対話の fish・bash では、略語が呼ぶ `agent-selector` は shell の function（`nix/pkgs/agent-selector/shell/` の `agent-selector.fish`・`agent-selector.sh`。`modules/agent-selector.nix` が fish の functions と `~/.bashrc` に置く）で、selector に `--emit-line <一時ファイル>` を付けて呼ぶ。selector は起こさず、組み立てた 1 行（bash と fish のどちらで読んでも同じ引数になる形。画面の `$ …` と同じ字）を書いて 0 で終わり、function がそれを history に入れてから `eval` で打つ。上矢印で同じ組をそのまま打ち直せる（Windows の PowerShell も同じ。`win/README.md` の「[agent-selector (c / cs / a / x)](../win/README.md#agent-selector-c--cs--a--x)」）
  - fish は `history append` で入れる（改行・CR を含む行も 1 項目のまま読み戻せる）。呼んだ行（abbr を広げた `agent-selector claude`）も history に残る
  - bash は `history -s` で、呼んだ行（`c` など）を選んだ行に置き換える。改行を含む行は history に入れずに打つ（`HISTTIMEFORMAT` の無い bash は HISTFILE に書くときに行で割り、次の bash で別の項目になる）。そのときは呼んだ行が残る
  - やめた（Esc・Ctrl+C。130）・端末でないなど selector が 0 で終わらなければ、何も打たず history にも入れない（終了コードは selector のもの）。打ったときの終了コードは打ったコマンドのもの
  - 非対話の shell（script・`bash -c`・`fish -c`）と fish 4.0 より前（`history append` が無い）では function は selector を直に呼び、今どおり selector が起こす。1 行に書き表せない引数（UTF-8 でない字）があるときも、selector が history に入れずに起こす
  - 設計は dotfiles-private の ADR 137（`docs/adr/137_agent_selector_shell_history_*`。ADR 132 の後続）
- 選択肢と既定を変えるときは `nix/pkgs/agent-selector/src/choice.rs`。試験は `nix/pkgs/agent-selector/tests/`（flake の checks の `agent-selector-test`・`agent-selector-lint`。1 行を本物の bash・fish に読ませる `tests/shell_line.rs` もこの中）と、shell の function の `nix/tests/agent-selector-history.test.sh`（`agent-selector-history-test`）。switch せずに端末で試すなら `nix run ./nix#agent-selector -- claude -c`

#### モデルの選択肢と既定を直す

選択肢のモデル・effort と既定（`nix/pkgs/agent-selector/src/choice.rs` の `*_MODELS`・`*_EFFORTS`・`*_DEFAULT_*`）は手で書いた一覧で、CLI に新しいモデルが出ても、CLI の既定のモデルが替わっても、自動では追わない。次のときに、その CLI で今使えるモデルを確かめ、増えた・替わった・消えたら直す。確かめてから直す PR を出すまでの流れは、repo skill `pjp-agent-models-check`（`.claude/skills/`。Claude Code で `/pjp-agent-models-check`）が持つ（各 CLI の一覧と突き合わせた表を出し、直すかを聞いてから直す）。

| いつ | 確かめる CLI |
| --- | --- |
| Windows に固定した版を上げたとき（`win/README.md` の「[Claude Code の新しい版が出たとき](../win/README.md#claude-code-の新しい版が出たとき)」「[Antigravity (agy) の新しい版が出たとき](../win/README.md#antigravity-agy-の新しい版が出たとき)」「[Codex CLI の新しい版が出たとき](../win/README.md#codex-cli-の新しい版が出たとき)」の最後の段） | 上げた CLI |
| `nix/pkgs/codex/releases.json`・`nix/pkgs/claude-code/releases.json` の版を上げて、Linux・macOS の codex・claude も Windows と同じ版に替わったとき（上の「Codex CLI の新しい版が出たとき」「Claude Code の新しい版が出たとき」の最後の段） | codex・claude |
| 月 1 回の点検（定期に回す一覧から repo skill を流す） | 3 つとも。Linux の agy は `setup --update` のたびに mise が latest（猶予 1 日）を入れ、自分でも上がるので、上げる手順が無い。ここで拾う |

確かめ方（codex と agy は、その CLI が入っているマシンで打つ）:

| CLI | モデル | effort |
| --- | --- | --- |
| codex | `codex debug models` の、visibility が `list` のもの（説明の「go-to」「most capable」などの語も見る） | 同じ出力の、モデルごとの reasoning effort の値 |
| agy | `agy models`（一覧はサーバから引くので、版を上げなくても増減する） | `agy --help` の `--effort` の値と、`agy models` の名前の末尾（`-high` など） |
| claude | CLI に一覧を出すコマンドは無い。会話で `/model` を打つと、その版が選ばせるモデルが出る。ID は Anthropic の models の docs（`https://platform.claude.com/docs/en/models/overview`）の「Latest models」の Claude API ID（退役は「All models」の印） | `claude --help` の `--effort` の値 |

- 直す所: `choice.rs` の定数を直し、前の値で repo を引いて、値を写した試験・文書・コメントを洗う（`rg -n --hidden -g '!.git' -F '<前の値>' .`）。直す所の一覧と確かめのコマンドは、repo skill の「5. 直す (PR)」
- 前の値で引くと、agent-selector の外で同じモデルを使う所（Claude Code の「[auto-compact の窓を 1M に固定する](#auto-compact-の窓を-1m-に固定する)」の `nix/files/claude/model-settings.json`・T3 Code の既定のモデルの `nix/files/t3-code/managed-settings.json`）も出る。claude のモデルを足す・既定を替えるときは、そこも揃えるかを決める
- 既定を替えるかはユーザーが決める（替える先は選択肢の一覧にある値）。agent-selector は Windows と Linux で同じ既定を使うので、既定にするモデルが、Windows の固定した版と Linux の版（`--version` で見る）の両方の一覧にあるかを見る。片方に無ければ、その版を上げてから既定にするか、今は選択肢に足すだけにする

### 公開の skill 置き場 (agent-skills)

どの環境でも使える公開の skill（図の `pjp-drawio`・`pjp-plantuml`・`pjp-d3js`、`pjp-dep-tools`・`pjp-dep-release-age`・`pjp-gh-pr-create`・
`pjp-gh-repo-create`・`pjp-repo-multi-agent`）は、public な [pollenjp/agent-skills](https://github.com/pollenjp/agent-skills) に置く。
そこでは Claude Code の plugin `pjp`（`/pjp:drawio` の形）としても配るが、dotfiles のマシンでは plugin を入れず、setup の手順
`bootstrap-agent-skills` が clone から、`nix/files/claude/skills/` と同じ render（`pjp render`。名前は `pjp-<名前>` のまま・`@SKILL_DIR@`・
条件ブロック (公開範囲は public)・`pjp-targets`）で配る（plugin も入れると、同じ skill が `pjp-drawio` と `/pjp:drawio` の 2 つ並ぶ）。dotfiles に残すのは、dotfiles の道具
（setup・hc とハブの道具・1Password の wrapper）と一緒に直す skill だけ（[`files/claude/skills/README.md`](files/claude/skills/README.md)）。
設計は dotfiles-private の `docs/superpowers/specs/2026-12-08-agent-skills-plugin-design.md`。

```sh
./nix/scripts/bootstrap-agent-skills.sh            # 取得 / 更新して配る
./nix/scripts/bootstrap-agent-skills.sh --status   # いま何を配ったか
./nix/scripts/bootstrap-agent-skills.sh --fetch-only  # clone (無ければ) か fetch と fast-forward だけ (配らない。setup の --self-update が使う)
~/dotfiles/setup --steps bootstrap-agent-skills    # 入口 (symlink) から呼ぶ場合
```

| 項目 | 中身 |
| --- | --- |
| clone | `https://github.com/pollenjp/agent-skills.git` を `$(ghq root)/github.com/pollenjp/agent-skills` へ（あれば fetch して fast-forward）。public なので HTTPS で、鍵も gh の資格情報も使わない。場所は `--dir`・`AGENT_SKILLS_DIR`・控え `~/.local/state/dotfiles/agent-skills-dir`（agent-skills-private の skill も、ここから clone を探す）・ghq の既定の順 |
| 配る先 | `claude.enable` なら `~/.claude/skills/<名前>/`、`agy.enable` なら `~/.gemini/config/skills/<名前>/`、`codex.enable` なら `~/.codex/skills/<名前>/`（`privateSkills.enable` によらない。off のエージェントの置き場所には触らない）。実体で書くのは `SKILL.md`・`references/**`・`pjp-env.txt` で、`scripts/`・`assets/` は clone を指す。agy と codex は無効 skill（`agy-skills.json`・`codex-skills.json` の `disabledSkills`）を除く |
| 片付け | 配った名前を `~/.local/state/dotfiles/<エージェント>-agent-skills.deployed.json` に控え、clone から消えた・配らなくなったものだけを消す（手で置いた skill・Nix 管理のものには触らない） |
| 配らないもの | dotfiles の `nix/files/claude/skills/` か agent-skills-private の `skills/`（`privateSkills.enable` のマシン）に同じ名前があるもの（agent-skills の方が譲り、setup が `!!` で知らせる。どちらかから消す。ただし agent-skills-private の `SKILL.md` に `metadata.pjp-public-export: true` があれば、agent-skills の方はその正本から `pjp render export-public` で作った写し（意図した両持ち）なので、`!!` を出さずに 1 行知らせて private の方を配る）・`.claude-plugin/plugin.json` を持つもの・置き先に、控えに無い中身のあるディレクトリや別の symlink・Nix 管理のものがあるもの（空のディレクトリは使う） |
| clone を進める時機 | `--update` のこの手順と、`--self-update`（本体に続けて `--fetch-only` で取る。[clone も進める](#clone-も進める)）。`--self-update` だけでは配らないので、配った写しは次の `--update` で揃う |
| 取れないとき | オフライン・未 commit の変更・履歴の分岐は警告して、手元の clone のまま配る（未追跡のファイルは数えない。origin が ssh の URL の clone も HTTPS に読み替えて取る）。clone が無い・clone に `skills/` が無い（agent-skills の main がまだ skill を持たない）なら何も配らず、前に配ったものも消さない（exit 0） |

- Windows は runner の手順 `claude-agent-skills`・`agy-agent-skills`・`codex-agent-skills`（clone は bootstrap が作り、`dotfiles --self-update` が
  進める。[`win/README.md`](../win/README.md#公開の-skill-置き場-agent-skills)）が同じものを配る
- skill を直すのは agent-skills の作業クローン（と、その PR）。配られた `~/.claude/skills/<名前>/` は写しなので、直しても次の setup で戻る
- skill の試験・skill の `flake.lock` の遅延の検査（`lock-age`）・plugin 向けの render は agent-skills の CI が受け持つ
- flake input にしないのは、skill を直すたびに dotfiles の `flake.lock` を上げる PR が要るのを避けるため（agent-skills の PR だけで届く）
- 順は private の bootstrap の後（[bootstrap の実行順](#bootstrap-の実行順)）。skill が private から agent-skills へ移ったとき、1 回の setup で
  入れ替わる
- agent-skills にある名前の skill を dotfiles の `nix/files/claude/skills/` に足し直すと、agent-skills が前に置いた実体に当たって、bootstrap が
  知らせるより先に home-manager の switch が止まる（`Existing file '…/.claude/skills/<名前>/SKILL.md' is in the way`）。どちらか一方に寄せ、dotfiles に
  戻すなら agent-skills の写し（`~/.claude/skills/<名前>`・`~/.gemini/config/skills/<名前>`・`~/.codex/skills/<名前>`）を消してから switch する

### private な skill 置き場 (claude-skills)

公開できない skill / agent / command は [`pollenjp/claude-skills`](https://github.com/pollenjp/claude-skills)（private）に置き、
**Nix ではなく `bootstrap-claude-skills.sh` が作業クローンへの symlink を張る**。

```sh
./nix/scripts/bootstrap-claude-skills.sh            # 取得 / 更新してリンクを張り直す
./nix/scripts/bootstrap-claude-skills.sh --status   # いま何が繋がっているか
~/dotfiles/setup --steps bootstrap-claude-skills    # 入口 (symlink) から呼ぶ場合
```

`$(ghq root)/github.com/pollenjp/claude-skills` へ clone し、`skills/` `agents/`
`commands/` `rules/` の中身を 1 つずつ `~/.claude/<種類>/` へ symlink する。冪等なので、
skill を足したあとや別マシンの変更を取り込むときに何度でも実行してよい。
「既存マシン更新」にも入っているので、`--update` するだけで別マシンの変更が入る。

```
~/.claude/skills/
├── manifest.json      <- Claude Code 管理 (実ファイル)
├── pdf/ docx/ ...     <- Anthropic 配信 (実ディレクトリ)
├── <公開してよいもの> -> /nix/store/…                       (nix/files/claude/skills/)
├── hc                 -> /nix/store/…-hc-claude-skill-<版>   (hc --skill から build。claude.nix)
├── <公開>/            <- ~/ghq/…/agent-skills/skills/… から実体展開 (bootstrap-agent-skills.sh)
└── <private>          -> ~/ghq/…/claude-skills/skills/…     (bootstrap-claude-skills.sh)
```

`nix/files/claude/` と同じく **中身を 1 つずつ**置く方式なので、5 系統が兄弟として
並ぶだけで衝突しない。同名のものが既にある場合は上書きせず警告して飛ばす。
skill と rule は `pjp render`（`nix/scripts/agent-render.sh`）で展開し、公開範囲は private（`<!-- @private -->` の文も出す。
private 側に同じ名前の無い公開の土台の skill は public で展開する。[`files/claude/skills/README.md`](files/claude/skills/README.md) の
「3 エージェント向けの条件分岐と対象指定」）。

`rules/` は拡張子・置き場所（frontmatter の `paths`）で絞った rule で、合うファイルを Claude が読み書きしたときに読まれる
（pack `lang` の rule は「その言語の skill を名前で呼ぶ」と言う）。`~/.claude/rules/` の中の symlink の rule も `paths` 付きで
読まれることを Claude Code 2.1.322 で確かめた（手順と結果は dotfiles-private の
`docs/superpowers/plans/2026-11-13-lang-prefs-pack-dotfiles.md` の「0. 確かめたこと」）。project の `.claude/rules/` の symlink は
外部の import の扱いで、承認の後も `paths` の無いものだけが読まれるが、`~/.claude/rules/` には当たらない。

#### 取得できないマシンでも止まらない

dotfiles は public なので、claude-skills を取れないマシン（鍵がまだ無い、メンバー
ではない、オフライン）でも setup を通したい。そのため**取得の失敗はエラーにせず、
警告を出して exit 0 する**。`setup.sh` は手順が 1 つでも失敗すると残りを走らせないので、
ここで落ちると後続の `bootstrap-*` まで巻き添えになる。

| 状況 | 挙動 |
| --- | --- |
| clone できない（鍵が無い / オフライン / `git` が無い） | `~/.claude/` には触らず、警告して終了 |
| clone はあるが取得できない（鍵が無い / オフライン） | 手元のクローンの内容でリンクを張り直し、警告を添える |
| 取得できたが fast-forward できない（履歴の分岐） | 同じ（ssh で取り直さない） |

取得できなかったときにリンクを**消しにいかない**のは重要で、掃除は「リンク先が
クローンの中を指しているか」で判定するため、クローンが無い状態で prune すると
別マシンで張ったリンクを全部消してしまう。

鍵が無いマシンで対話プロンプト（`known_hosts` の確認など）に固まらないよう、
`GIT_TERMINAL_PROMPT=0` と `ssh -o BatchMode=yes` で即座に失敗させている。
`dotfiles.agents.gitViaGh.enable` のマシンでは、clone も取得も gh の資格情報で先に試す
（[setup の取得も gh で先に試す](#setup-の取得も-gh-で先に試す)）。

#### なぜ flake input にしないのか

**claude-skills は private で、この dotfiles は public。** flake input にすると:

- public な `flake.lock` に private repo の URL と rev が載る
- GitHub Actions の `nix flake check` が fetch できずに落ちる
  （deploy key か PAT をリポジトリに足さないと直らない）

加えて skill は試行錯誤しながら書くもので、store 管理だと 1 文字直すたびに
commit → push → `flake update` → `home-manager switch` が要る。作業クローンへ
symlink すれば編集がそのまま反映される（`nix/files/claude/skills/README.md` に
書いてある「試行錯誤中は直接置く方が早い」の問題がそもそも起きない）。

引き換えに rev の pin は無くなるが、pin したければクローン側で `git checkout <tag>` すればよい。

clone / pull はネットワークアクセスを伴うため `home.activation` には入れていない
（`bootstrap-mise.sh` と同じ理由。`home-manager switch` は hermetic に保つ）。

#### 掃除の判定

台帳は持たず、**リンク先が作業クローンの中を指しているか**だけで自分の張ったリンクを
判定する（`nix-managed-guard.sh` が `/nix/store` を指すかで判定しているのと同じ考え方）。
そのため Claude Code 管理のものや Nix 管理のものには触れない。
クローン先を引っ越した場合に備えて、最後に使ったパスだけ
`~/.local/state/dotfiles/agent-skills-private-dir` に控えている（残存する旧 `claude-skills-dir`・`agy-skills-dir`・`codex-skills-dir` は削除する）。

#### ⚠️ 反映されるのと commit されるのは別

store 管理ではないので `~/.claude/skills/<名前>/` は**書き込める**。`nix-managed-guard.sh`
も（`/nix/store` を指さないので）止めない。編集はそのまま効くが、実体は
claude-skills の作業クローンなので **commit / push しないと他のマシンには届かない**。

#### ハブと子の土台の skill（claude-skills に同じ名前がある間は譲る）

ハブと子の skill（`pjp-hc-hub`・`pjp-hc-child`・`pjp-hc-hub-panel`・`pjp-hc-hub-panel-qa` と hc の pack の入口 `pjp-pack-hc`、Orca のハブの
`pjp-orca-hub`）は、公開できる土台を `nix/files/claude/skills/` に置いた（private な足し分は claude-skills の `pjp-hc-hub-private`・
`pjp-hc-child-private`。dotfiles-private の ADR 124）。どのホストに置くかは `nix/lib/groups.nix` の `skills` の表で決まる（Linux は hc が入る
ホスト `dotfiles.herdrCore.enable`。表の道具が off のホストには置かない。Windows の runner も同じ表の Windows の並びで決める。`pjp-orca-hub` は
土台の `pjp-hc-hub` を読み替えて使うので、Windows では Orca (`windowsOrca`) と `herdrHub` の両方が要る）。

claude-skills の片付けの PR までは claude-skills にも同じ名前の写しがあり、その間は claude-skills の写しを使う（dotfiles が譲る）:

| ホスト | 置き方 |
| --- | --- |
| agent-skills-private を使わない（`dotfiles.privateSkills.enable = false`） | home-manager が `~/.claude/skills/<名前>` に張る |
| claude-skills を使う | home-manager は張らず、名前と store のパスを `~/.local/state/dotfiles/claude-base-skills.tsv` に書く。`bootstrap-claude-skills.sh` が、claude-skills の clone に同じ名前があればそちらを張り、無ければ（片付けの PR の後・clone を取れない）この store のパスを張る |

前に張った土台のリンクは、リンク先が store のパスの形（`/nix/store/<32 字>-<名前>`）かで見分ける（store のパスが替われば張り替え、
表から外れた名前のものは外す）。clone を取れないときは、clone へのリンク（前に張った claude-skills の写し）は張り替えない。確かめるのは
flake の checks の `claude-hub-skills`（置き方）と `bootstrap-claude-skills-test`（張り方）。

### 旧 herdr をやめた

WSL・Linux の herdr の TUI（旧 herdr。`herdr` コマンド）と、その上の集約ハブ・子の仕組みはやめた。ハブと子は herdr-app と
hc（herdr-core）のもの（[ハブと子の道具 (pjp-tools)](#ハブと子の道具-pjp-tools)・[herdr-core (hc) を Nix で入れる](#herdr-core-hc-を-nix-で入れる)）を使う。
Windows の herdr の TUI も、続けてやめた（[`win/README.md`「herdr の TUI をやめた」](../win/README.md#herdr-の-tui-をやめた)。Windows の PC から手で外す手順もそこ）。
Windows の herdr-app と hc は残す。

| やめたもの | 中身 |
| --- | --- |
| herdr の TUI | herdr を包んだ実行ファイル・`~/.config/herdr/config.toml`・fish と bash の abbr / alias（`h`・`hss`・`hls`・`ha`・`hkill`・`hdel`・`hst`・`hreload`・`hsvstop`・`hr`）・herdr の skill（`~/.claude/skills/herdr`・`~/.gemini/config/skills/herdr`・`~/.codex/skills/herdr`）・herdr の pane の中だけの `FORCE_HYPERLINK=1`（fish・bash）・vim の `$HERDR_ENV` の枝。repo の `nix/scripts/check-herdr-keys.sh` と CI の lint の手順も外した |
| ssh の agent の固定名 | `pjp-agent-link`・`ssh-agent-link`・`~/.ssh/rc`・`pjp-agent-link-watch.{path,service}`・Linux の `~/.ssh/config` の `SetEnv PJP_SSH_CLIENT`・starship の `custom.pjp_ssh_client`・fish と bash の ssh-agent の起こし方の「固定名（`~/.ssh/agent.sock`・`~/.ssh/agent.<session>.sock`）では何もしない」の除外 |
| 旧ハブ `~/h` | setup の手順 `bootstrap-herdr-hub`（private な skill の `hub-init.sh` で `~/h` を作っていた） |
| 見回り役 | systemd の user service `pjp-dev-tracker-inbox`（チケットのコメントを旧 herdr のハブの会話へ打っていた）と、それを起こし直す setup の手順 `bootstrap-dev-tracker-inbox` |
| hook の旧 herdr の道 | `ssh-agent-notice.sh` の herdr の通知・workspace の印での子の見分け・`pjp-agent-link` の記録の読み（承認の画面の接続は、口のファイルの時刻と、より新しい接続の時刻だけを出す）と、`op-reason-guard.sh` の旧 herdr の子の枝（どこからはいつも「この会話」）。子の見分けは hc の端末だけ（[1Password の SSH 承認を知らせるフック](#1password-の-ssh-承認を知らせるフック)・[op.exe の直打ちを止め、承認の拒否のあとは問いを出させるフック](#opexe-の直打ちを止め承認の拒否のあとは問いを出させるフック)） |
| pjp-tools の旧 herdr の道 | `pjp hub hello` の `worktree/<名前>` の branch の点検・`pjp hub bake` の `wsl:` の行・`pjp pack` が見るハブの雛形の `pjp-herdr-hub` |

option は、ホストのファイルを壊さないよう消さずに残した。

- `dotfiles.herdr.enable`・`dotfiles.devTracker.inbox.enable`（旧名 `dotfiles.claude.devTracker.inbox.enable` も）は、書いても何もしない。
  書いたホストの switch には「…はやめました」の警告が出る（評価は止めない。setup の[警告のまとめ](#途中の警告のまとめ)にも `[switch]` で
  載る）。ホストのファイル（dotfiles-private に登録したファイル・`~/dotfiles/flake.nix` の `tmp`・`initial`）から行を消す（登録したファイルは
  `pjp-dotfiles-register-host` skill で直す）
- 設定グループの表（`nix/lib/groups.nix`・[`nix/groups.md`](./groups.md)）から `herdr`・`devTrackerInbox` の行を外した
- `dotfiles.herdr.hub.enable`（表の `herdrHub`）は残す。読むのは Windows の runner だけ（ホストの値の `[tools] herdrHub`。herdr-app のハブ
  `%USERPROFILE%\h`）で、Linux の setup と home-manager は読まない（書いたままでも何もせず、警告も出ない）。「`herdr.enable` と
  `privateSkills.enable` が要る」の評価の止めは外した
- 公開の登録簿（`nix/hosts/default.nix`）の型と `sandbox`、ローカル flake の雛形（`tmp` の例と `--initial` の `initial`）から
  `dotfiles.herdr.enable`・`dotfiles.herdr.hub.enable` の行を外した。雛形の版の印が変わるので、setup が移すよう知らせる
  （[雛形が新しくなったら](#雛形が新しくなったら)。コーディングエージェントなら `pjp-dotfiles-apply-all` skill の [`references/local-flake-migrate.md`](./files/claude/skills/pjp-dotfiles-apply-all/references/local-flake-migrate.md)）。手元の `tmp`・`initial` に
  この行があれば、移すときに消す。`dotfiles.herdr.hub.enable` の行を消すと、compare は `group.json` の `herdrHub` の違いを出す（Linux では
  読まないので、入るものは変わらない）

残したもの:

- Windows の herdr-app と hc（herdr-core）。前はここに Windows の herdr の TUI（winget の `Herdr.Herdr`・`win/herdr/`・runner の手順・
  PowerShell の `h*`）と Windows の ssh の設定の `SetEnv PJP_SSH_CLIENT` も残していたが、続けてやめた
  （[`win/README.md`「herdr の TUI をやめた」](../win/README.md#herdr-の-tui-をやめた)・[「ssh の設定」](../win/README.md#ssh-の設定)）
- herdr-core の包みと `pjp child new` が、漏れた旧 herdr の env（`HERDR_ENV` など）を外す所。前に旧 herdr の pane から立てた core が
  動いている間の守り（[hc の core の env と hc の子の PATH](#hc-の-core-の-env-と-hc-の子の-path)）
- `pjp hub init`・`check`・`hello` の、旧ハブ（`git config pjp.hub.skill` の無い `~/h`）の見分け。`pjp hub init` は書き換えずに止まり、
  `pjp hub hello` は旧 herdr のハブだと出す。hc 版のハブにするなら `git -C ~/h config pjp.hub.skill pjp-hc-hub` を付けて
  `pjp hub init --dir ~/h` を打つ（Linux の hc 版のハブは setup では作らない）
- WSL の `xdg-open`（[WSL の xdg-open](#wsl-の-xdg-open)。Linux の CLI が呼ぶ）

switch の後に消えるもの・手で消すもの:

| もの | どうなるか |
| --- | --- |
| home-manager が置いていたもの（`~/.config/herdr/config.toml`・`~/.ssh/rc`・profile の `herdr`（包んだもの）・`pjp-agent-link`・`ssh-agent-link`・herdr の skill の link） | 次の switch（`~/dotfiles/setup --update`）で home-manager が消す |
| user の unit（`pjp-dev-tracker-inbox.service`・`pjp-agent-link-watch.{path,service}`） | 同じ switch で home-manager（sd-switch）が止めて外す |
| 動いている旧 herdr の server | 止まらない。switch の前に `herdr server stop`（named session は `herdr session stop <名前>`）で止める。switch の後は包んだ `herdr` が PATH に無いので、server のプロセスを止めるか、マシン（WSL）を立ち上げ直す |
| 控え（`~/.local/state/pjp-agent-link/`・`~/.local/state/pjp-ssh-agent-notice/` の `herdr-down` など）と固定名の symlink（`~/.ssh/agent.sock`・`~/.ssh/agent.<session>.sock`） | 残る。もう読むものは無いので消してよい（固定名は旧 herdr の server を止めてから） |
| Windows の `herdr.exe`（`hr`）が ssh 先に入れた `~/.local/bin/herdr` | home-manager のものでないので残る（PATH の `herdr` も残る）。要らなければ消す |
| `~/h` とその worktree（`~/.herdr/worktrees/h/`） | 残る。使わないなら消してよい（消す前に未 commit のものが無いか見る）。PR の無い子 (ブラウザの作業など) の置き場所に使う・hc 版のハブにするなら残す |
| NixOS などの ssh 先の sshd の `AcceptEnv PJP_SSH_CLIENT` | 別の repo の設定なので、ここでは外さない。残っても害は無い |

### 長い応答を読む web ビューア (cc-pages)

[`pollenjp/cc-pages`](https://github.com/pollenjp/cc-pages)（public OSS）は、Claude Code の長い応答を HTML のページとして
手元に残し、ブラウザで読むためのツール。skill の `pjp-cc-page` が `cc-pages new` でページを書き、
常駐する daemon（`cc-pages serve`）が `http://localhost:7777` で見せる。Dev Tracker が off かつ `ccPages` が on のホストでは、簡易タスク管理（`pjp-cc-pages-tracker`）としても使う。

更新のたびに dotfiles の `flake.lock` を上げる手間を省くため、**バイナリは Nix ではなく `bootstrap-cc-pages.sh` が HTTPS（資格情報なし）で取得・ビルドして置く**（既存 clone の origin が SSH でも fetch 時に HTTPS へ読み替える）。
Nix が置くのは daemon の unit と `config.toml` だけ。

| 段 | すること | 決める場所 |
| --- | --- | --- |
| `switch` | `~/.config/systemd/user/cc-pages.service`（`~/bin/cc-pages serve` を常駐させる）を置く。`dotfiles.ccPages.port` を選んだマシンには `~/.config/cc-pages/config.toml` も置く | `home/modules/cc-pages.nix` |
| bootstrap | `$(ghq root)/github.com/pollenjp/cc-pages` へ clone（あれば取得して fast-forward）→ `go build` して `~/bin/cc-pages` へ symlink → unit を enable して再起動 | `scripts/bootstrap-cc-pages.sh` |

```sh
./nix/scripts/bootstrap-cc-pages.sh            # 取得 / 更新してビルドし、daemon を再起動する
./nix/scripts/bootstrap-cc-pages.sh --no-pull  # pull せず、手元のクローンでビルドし直す
./nix/scripts/bootstrap-cc-pages.sh --status   # いまの状態 (クローン・バイナリ・daemon・ビューアの URL) を見る
systemctl --user status cc-pages               # daemon の状態
```

- 冪等なので `--update` のたびに走り、cc-pages の更新もこれで入る
- 待ち受けとデータの置き場は、既定で `127.0.0.1:7777` と `~/.local/share/cc-pages`。port はローカル flake で
  変える（[待ち受けの port を変える](#待ち受けの-port-を変える)）
- clone 先は `--dir` → `$CC_PAGES_DIR` → `$(ghq root)/github.com/pollenjp/cc-pages` の順に決まる
- ビルドに使う `go` は `bootstrap-mise.sh`（order 10）が入れる
- daemon を起こすのは Linux の user の systemd だけ。darwin には launchd の agent を置いていないので、
  バイナリは作るが常駐はしない
- `cc-pages` が PATH（`~/bin`）に無いマシンでは、skill はページを作らずにターミナルで答える
- 会話のトップページの「リンク」の節には、Stop フックが会話に出たリンクを全部残す（footer の 5 枠から溢れたものも）。status line の
  先頭の `📄top` から開ける（[溢れたリンクを会話のトップページに残す](#溢れたリンクを会話のトップページに残す)）

#### 待ち受けの port を変える

7777 がほかと衝突するマシンでは、そのホストの `mkHome` の `modules`（dotfiles-private に登録したファイルか、
`~/dotfiles/flake.nix` に足したホスト）で port を選ぶ。

```nix
modules = [
  {
    dotfiles.ccPages.port = 7778;
  }
];
```

`~/dotfiles/setup --update`（switch だけでもよい）で効く。home-manager が `~/.config/cc-pages/config.toml` に
`addr = "127.0.0.1:7778"` を書き、port が変わった switch で `cc-pages.service` を再起動する。
bind 先の `127.0.0.1` は変えない（LAN には出さない）。

- daemon（`cc-pages serve`）も、skill がページを作る `cc-pages new`（返すリンク）も、この config.toml を読む。
  unit の環境変数（`CC_PAGES_ADDR`）で渡さないのは、`cc-pages new` に届かずリンクが 7777 のまま残るため
- 書かなければ（既定の `null`）config.toml は置かず、cc-pages の既定の 7777 で待ち受ける
- port を書いたマシンでは config.toml を home-manager が持つ。手で書いた config.toml があると switch が
  「既にファイルがある」で止まるので、退けてから switch する
- port を変える前に作ったページのリンク（`http://localhost:7777/…`）は開けなくなる。ページそのものは
  `~/.local/share/cc-pages` に残っている
- いまの URL は `bootstrap-cc-pages.sh --status` の「ビューア」に出る（config.toml の `addr` から組む）
- Claude Code の footer の cc-page のバッジも、この port のページだけを拾う
  （[footer に会話のチケットと PR と cc-page のリンクを出す](#footer-に会話のチケットと-pr-と-cc-page-のリンクを出す)）。
  `--update` なら規則も続けて新しい port になる。switch だけのときは `bootstrap-claude-footer-links.sh` を打つ
- status line の先頭の `📄top` も、この port の `/s/<session_id>/` を指す（switch で変わる。[statusLine](#statusline)）

#### 取得できないマシンでも止まらない

`bootstrap-agent-skills.sh` と同じく、**取得やビルドの失敗はエラーにせず、警告を出して exit 0 する**。

| 状況 | 挙動 |
| --- | --- |
| clone できない（オフライン / ネットワーク制限） | `~/bin` にも systemd にも触らず、ビューア無しで続ける |
| clone はあるが取得できない（オフライン / ネットワーク制限） | 手元のクローンの内容でビルドする |
| 取得できたが fast-forward できない（履歴の分岐） | 同じ |
| `go` が無い / ビルドに失敗する | daemon は起こさない |
| user の systemd が無い / unit がまだ無い | バイナリだけ置き、daemon は起こさない（手で動かすなら `~/bin/cc-pages serve`） |

unit は `ConditionFileIsExecutable=%h/bin/cc-pages` でバイナリの有無を見る。バイナリが無いマシンでも
`cc-pages.service` が failed で残らず、条件不成立として静かに飛ばされる。

public OSS のため SSH 鍵も `gh` ログインも要らず、`--update` のたびに HTTPS で更新を取り込める。

### 管理しないもの

`settings.json`（権限の「常に許可」などで書き換わる）、`skills/manifest.json` と
Anthropic 配信 skill、`plugins/`、実行時の状態（`projects/` `sessions/` など）、
`claude-skills` の中身（上記のとおり作業クローンへの symlink で繋ぐ）。
`settings.json` のうち `bootstrap-claude-*.sh` が書くキー（フック / statusLine / `env` の
`GIT_CONFIG_*` と `CLAUDE_CODE_SHELL`・`CLAUDE_CODE_PLUGIN_PREFER_HTTPS`・`CLAUDE_CODE_SEND_FEEDBACK`・`DISABLE_FEEDBACK_COMMAND` / `skillOverrides.pjp-cc-pages-tracker`・`skillOverrides.pjp-dev-tracker`・`skillOverrides.pjp-t3-hub` / `footerLinksRegexes`）だけは、script が冪等に上書きする。
`skillOverrides` の pack の skill と claude.ai から同期された skill の key は、控えと比べて書き・戻す（手で書いた値は残す。[前述](#書いた-key-の控えと戻し)）。

## mise との役割分担

| 対象 | 管理者 |
| --- | --- |
| グローバルな CLI ツール | Nix (`home/modules/packages.nix`) |
| 言語ランタイム (go / node) | mise |
| プロジェクト毎のツール固定 | mise (`mise.toml`) |
| `claude`（Claude Code） | Nix（`nix/pkgs/claude-code`。GitHub の release の build 済みの binary を Windows と同じ版で。[後述](#claude-は-nix-の-package-で入れる)） |
| `cursor-agent`（Cursor の CLI） | mise（この表の例外。`dotfiles.cursorAgent.enable` のホストだけ。[理由と入れ方](#cursor-agent-も-mise-に置いている理由)） |
| `python3` | Nix（`home/modules/python.nix`。言語ランタイムだが、プロジェクトで切り替えず道具の前提として使う。[後述](#python3-と-uv)） |

### `claude` は Nix の package で入れる

`claude`（Claude Code）は、グローバルな CLI として上の表どおり Nix で入れる。nixpkgs の `claude-code`（版が `flake.lock` を上げるまで動かない）でも、
前の mise の `claude@latest`（猶予 1 日。手元ごとに版がずれ、Windows とも揃わない）でもなく、公式の GitHub の release（`anthropics/claude-code` の
tag `v<版>`）の `claude-<platform>.tar.gz` を、Windows（`win/claude-code/Install-ClaudeCode.ps1`）と同じ版で入れる（`nix/pkgs/claude-code`。
`home/modules/packages.nix` が `dotfiles.claude.enable` のホストの `home.packages` に入れる）。設計は dotfiles-private の
`docs/superpowers/specs/2026-12-22-claude-code-github-release-design.md`。

| 項目 | 中身 |
| --- | --- |
| 版と sha256 | `nix/pkgs/claude-code/releases.json` の 1 か所（target は `darwin-arm64`・`linux-arm64`・`linux-x64`・`win32-arm64`・`win32-x64`。Windows も CI の `nix/scripts/check-claude-code-version.sh` も読む）。sha256 は release の `SHASUMS256.txt` と GitHub の asset の digest と同じ値で、CI が `SHASUMS256.txt.sig` を隣の `release-key.asc`（Anthropic Claude Code Release Signing。指紋 `31DD DE24 DDFA B679 F42D 7BD2 BAA9 29FF 1A7E CACE`）で確かめる |
| 置き方 | 実体（Bun で build した単一の実行ファイル）を `libexec/claude-code/claude` に置き、`bin/claude` はそれを起こす包み（makeWrapper。動いている process の名前は `claude` のまま）。Linux は `autoPatchelfHook` で interpreter を store の glibc に向け（NixOS に `/lib64/ld-linux-x86-64.so.2` は無い）、strip はしない（埋め込んだ JS の `.bun` の section が落ちる）。macOS の署名は変えない |
| 自動更新 | 包みが `DISABLE_AUTOUPDATER=1`・`DISABLE_INSTALLATION_CHECKS=1`・`FORCE_AUTOUPDATE_PLUGINS=1`（既定。外から 0 を渡せば止まる）を立てる。package manager の置き場所でない claude は、store の中でも自分を native の install と読み、`~/.local/share/claude/versions` に新しい版を落として `~/.local/bin/claude`（PATH で profile より前）を張るため。同じ値は settings.json の `env` にも書く（[後述](#claude-code-の自動更新を止める)） |
| 確かめ | flake の checks の `claude-code-test`（全 system）が `claude --version` と、Linux では `claude doctor` の `Auto-updates: disabled` も照らす（macOS の sandbox の doctor は確かめていない）。switch せずに試すなら `nix run ./nix#claude-code -- --version` |
| 上げ方 | `win/README.md` の「[Claude Code の新しい版が出たとき](../win/README.md#claude-code-の新しい版が出たとき)」（`releases.json` を上げる PR で、Windows と一緒に上がる） |

- `claude doctor` は `Running: native`・`Auto-updates: disabled (set by env: DISABLE_AUTOUPDATER)`・`No installation issues found` を出す（Path は store の
  `libexec/claude-code/claude`）。`claude update`・`claude install` は打たない（手で打つと `~/.local/share/claude` に native の版を入れる）
- 前に mise で入れた claude（`~/.config/mise/config.toml` の `[tools]` の `claude = "latest"`）が残っていると、`mise activate` が置き場所を PATH の前に足し、
  固定した版より先に引かれる。`bootstrap-mise.sh` は、Claude Code を入れるホスト（`dotfiles.claude.enable`）で home-manager の profile に claude が
  あれば（`~/.nix-profile/bin/claude`・`/etc/profiles/per-user/<名前>/bin/claude`）、`mise unuse -g --no-prune claude` で `[tools]` から外す。入れてあった版は
  消さない（動いている claude の実体を消さない。`mise prune` か週 1 回の掃除（`dotfiles.cleanup.enable`）で消える）。profile に claude がまだ無い
  （switch の前に `--steps bootstrap-mise` だけを流した）なら外さずに警告する。Claude Code を入れないホストでは外すコマンドを 1 行出すだけ
  （[ADR 057](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/057_host_setting_groups_20261115T111656JST/README.md)）
- `claude-account`・`bootstrap-claude-plugins.sh`・`bootstrap-claude-accounts.sh` は PATH の claude（素の claude の wrapper は飛ばす）を使い、PATH に無ければ
  profile（`~/.nix-profile/bin/claude`・`~/.local/state/nix/profiles/profile/bin/claude`）を直に見る（前は `mise which claude`）。hc の子を立てる `pjp child new`
  も、子のマシンの PATH に無ければ profile を見て、それも無ければ前の mise の置き場所（`~/.local/share/mise/installs/claude/latest/claude`）を見る
- 2.1.354 は、出てから 7 日たつ前に固定した（Opus 5.6 を使うための、ユーザーが決めた 1 回だけの例外）。次の版からは、ほかと同じく出て 7 日たってから上げる

### 遅延をその 1 回だけ変える

遅延をその 1 回だけ変える alias / abbr を bash・fish の両方に置いている。
`config.toml` は書き換えないので、以後の素の `mise` は settings の遅延（既定の 9d か、上書きの上限）のまま。

| 名前 | 短縮形 | 中身 | 使いどころ |
| --- | --- | --- | --- |
| `mise_with_no_release_age` | `mise0` | `MISE_MINIMUM_RELEASE_AGE=0d mise` | 1 日も待てないとき（出たばかりの版にしか無い修正が要るなど）。`mise0 use -g <道具>@latest` |
| `mise_with_one_release_age` | `mise1` | `MISE_MINIMUM_RELEASE_AGE=1d mise` | `setup.sh --update` を待たずに agy を上げるとき（`mise1 use -g aqua:google-antigravity/antigravity-cli@latest`）や、9d の他のツールを 1d で取るとき |

### `~/.config/mise/config.toml` は Nix 管理下に置かない

mise が実行時に書き換えるファイルなので store には置けない。設定の投入も
mise 自身のコマンドで行う（config.toml は mise のスキーマであり、Nix 側に
スナップショットを持たせると形式変更への追随が必要になるため）。

**新規マシンで実行する（冪等なので更新時も毎回走る）:**

```sh
./nix/scripts/bootstrap-mise.sh
```

`[settings]`（`minimum_release_age` / `lockfile` / `fetch_remote_versions_timeout`）と、`[tools]` に
言語ランタイム（`go` / `node`）・mise の補完に要る `usage`（`aqua:jdx/usage`）を入れる（`claude` は入れない。前に入れた `claude` が
`[tools]` に残っていれば外す。[前述](#claude-は-nix-の-package-で入れる)）。`mise settings set` は該当キーだけを触るので冪等で、既存の `[tools]` も壊さない。`minimum_release_age` は
option の値（既定の 9d か、期間付きの上書きの上限。[後述](#遅延-minimum_release_age-を期間付きで緩める)）を書く。
Windows の mise は、同じ 3 つの値（`minimum_release_age` は option の既定）を `win/mise/dotfiles-settings.toml` で持つ
（Windows の runner の試験が、ここの `mise settings set` の行と option の既定に突き合わせる。[`win/README.md`「mise の設定」](../win/README.md#mise-の設定)）。
ここの値を変えたら、そのファイルも同じ PR で変える。

> ネットワークアクセスとインストールを伴うため `home.activation` には入れていない。
> `home-manager switch` は hermetic に保つ方針。

> ⚠️ **既存マシンでは、旧経路（`main.bash` のシェル設定）が書き込んだ 16 エントリが自動では消えない。**
> マシン毎に一度だけ `~/.config/mise/config.toml` を手で編集し、`[tools]` には `bootstrap-mise.sh` が書く名前
> （今は `aqua:jdx/usage` / `go` / `node`。agy を入れるホストは `aqua:google-antigravity/antigravity-cli`、Rust の道具を使うホストは `rust` も）だけを残すこと。消さないと mise の shim が PATH 先頭にいるため
> Nix 側のツールが使われない。旧経路と前の `setup` が書いた短縮名の `usage` も消す（今は `aqua:jdx/usage` を書く。
> 同じ道具で、短縮名だと backend を mise が選ぶ）。
> `setup.sh` は、`[tools]` に残っている名前のうち `bootstrap-mise.sh` が書かないものを、実行後の「残りの手作業」に
> 手順 5 として並べる（片付いていれば何も出さない）。書く名前は `bootstrap-mise.sh` のヘッダの `# mise-tools:` から読む
> （[実行順の `# order:`](#bootstrap-の実行順) と同じく、`setup.sh` 側に一覧を持たない）。`bootstrap-mise.sh` の
> `mise use -g` を足す・変えるときはヘッダも直す（`nix/tests/bootstrap-mise.test.sh` が突き合わせる）。

### 遅延 (minimum_release_age) を期間付きで緩める

`bootstrap-mise.sh` は `setup --update` のたびに、`config.toml` の `minimum_release_age` に遅延を書く。値は option で決める
（[ADR 030](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/030_mise_release_age_overrides_20261023T010148JST/README.md)・[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-10-22-mise-release-age-overrides-design.md)）。`flake.lock` の猶予
（[前述](#新しすぎる-revision-を-pin-しない-minimumreleaseage-相当)）とは別の口で、こちらは mise が入れるツールだけに効く。
mise 本体は nixpkgs から入るので、その版を急いで上げるのはこちらではなく [nixpkgs の猶予の例外](#猶予の日数と例外-release-agenix)
（2026-10 の mise 2026.10.17 は一部 (upstream から) の例外で入れている）。

| option | 既定 | 中身 |
| --- | --- | --- |
| `dotfiles.mise.minimumReleaseAge` | `"9d"` | 遅延。日の単位（`<数>d`）だけ |
| `dotfiles.mise.releaseAgeOverrides` | `[ ]` | 期間を区切って遅延を緩める上書きの list。項目は `from`（必須。`YYYY-MM-DD`）・`zeroDays`（既定 1）・`reason`（既定 `""`） |

脆弱性の修正版を出た日に入れたいときのように、しばらく遅延を緩めたいときに上書きを足す。手で
`mise settings set minimum_release_age 0d` としても次の `--update` で既定に戻るが、上書きは option なので戻らない。
上書きのあいだは別の repo の `mise install`・`mise up` も新しい版を取る。1 回だけ外すなら、今までどおり
`mise0` / `mise1`（[前述](#遅延をその-1-回だけ変える)の表）でよい。入れた版は、上書きが終わって遅延が戻っても
古い版へは戻らない（mise 2026.8.6 で実測）。

項目は「from の日から zeroDays 日（from の日を含む）のうちに出た版まで取る」と読む。取る版の上限（from + zeroDays − 1 の
日の終わり）を書くので、その日までは遅延 0d と同じに新しい版を取り、その後は上限を据え置いたまま遅延が 1 日ずつ伸びる。
上限 + 既定の遅延を過ぎると、上書きが無いときと同じに戻る（その後の `--update` で既定を書き直す）。日付は Asia/Tokyo で読む
（時刻帯が UTC のマシンでも同じ日に切り替わる）。

| 日（既定 9d） | `zeroDays = 1` | `zeroDays = 3` |
| --- | --- | --- |
| 10/22（from） | 0d | 0d |
| 10/24 | 約 2d | 0d |
| 10/27 | 約 5d | 約 3d |
| 10/31 の終わり | 上書きが終わる | 約 7d |
| 11/2 の終わり | | 上書きが終わる |

登録した全 PC に効かせるなら、dotfiles-private の `nix/shared/` に module を置く（[dotfiles-private に登録したホスト](#dotfiles-private-に登録したホスト)）。
1 台だけなら、そのホストの `modules`（dotfiles-private の `nix/hosts/<ホスト>.nix` か、ローカル flake の `tmp`。`mkHome` の
引数ではない）に同じ形で書く。list は書いた所どうしでつながる。

```nix
# dotfiles-private の nix/shared/mise-release-age.nix (例)
{
  dotfiles.mise.releaseAgeOverrides = [
    {
      from = "2026-10-22";
      zeroDays = 3;
      reason = "脆弱性の修正版を入れる";
    }
  ];
}
```

option の値は home-manager が `~/.local/state/dotfiles/mise-release-age.json` に置き（`home/modules/mise-release-age.nix`）、
`bootstrap-mise.sh` が今日の日付と比べて書く値を決める（home-manager の評価は今日の日付を読めないため）。反映は
`~/dotfiles/setup --update`（switch だけでは `config.toml` に届かない）。

- from が今日より先の項目は写さない（`まだ始まっていない上書き: …` の行が出る）
- 上書き中の項目のうち、上限がいちばん新しいものの上限（`2026-10-24T23:59:59+09:00` の形）を書き、1 行で知らせる。
  入っている tool は上げないので、新しい版は `mise up`（tool を絞るなら `mise up uv`）で入れる

  ```
  ==> mise の遅延を上書き中 (理由: …): 2026-10-24 の終わりまでに出た版を取る。2026-11-02 の終わりで上書きが終わり、その後の setup --update で既定の 9d に戻す。…
  ```

- `claude` も、上限の方が 1d より新しい版を取るあいだ（上限の日の翌日まで）は上限で入れる（on のホストの `cursor-agent` の版も、
  同じ遅延で引く）
- 終わった項目は写さず、[警告のまとめ](#途中の警告のまとめ)に `[bootstrap-mise]` で出す。書いた所から PR で消す
  （消し忘れても害は無い）
- 毎日流す timer は無い。`--update` を打たない日が続いても mise には上限が残るだけで、ずれるのは新しい版を取らない側
  （守りは緩まない）。次の `--update` で既定に戻る
- 状態ファイルが無い（switch の前の世代）・壊れているときは、警告して 9d を書く

### `cursor-agent` も mise に置いている理由

Cursor の CLI（mise の registry の名前は `cursor-agent`、別名 `cursor-cli`）は、agy と同じ理由（リリースの頻度が
`flake.lock` の更新の周期に合わない）で mise に置く。ただし**既定では入れず**、ホストで `dotfiles.cursorAgent.enable = true` に
したマシンにだけ入れる（[ADR 051](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/051_cursor_agent_opt_in_pinned_20261110T180826JST/README.md)・[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-11-10-cursor-agent-opt-in-design.md)）。
中身は Cursor が `downloads.cursor.com` で配る配布物（公式のインストーラが入れるものと同じ）で、registry の http backend が取る。

#### ホストで on にする

使うマシンのホストの `modules`（dotfiles-private の `nix/hosts/<ホスト>.nix` か、`~/dotfiles/flake.nix` の tmp。`mkHome` の
引数ではない）に書く。

```nix
modules = [
  { dotfiles.cursorAgent.enable = true; }
];
```

- **行を足すのは、この option を持つ本体が merge された後。** 先に足すと、まだ option の無い本体でそのホストの評価が止まる
  （option `dotfiles.cursorAgent` が無い）。その PC では `~/dotfiles/setup --self-update --update` で、本体を新しくしてから当てる
- 反映は `~/dotfiles/setup --update`。`switch` だけでは宣言も版も変わらない

#### 宣言を入れた版に固定する

| どこで | 何を |
| --- | --- |
| `home/modules/cursor-agent.nix` | on / off を `~/.local/state/dotfiles/cursor-agent.json`（`{"enable": <bool>}`）に置く。off のホストにも置く（switch の前の世代と見分けるため） |
| `files/mise/conf.d/cursor-agent.toml` | 宣言の雛形。registry から変えるのは `bin_path` と `postinstall` だけ（何をなぜ変えるかはファイルの先頭）。版の所は `@version@` |
| `scripts/bootstrap-mise.sh` | on なら版を決め、雛形の `@version@` を替えて `~/.config/mise/conf.d/dotfiles-cursor-agent.toml` に書き、`mise install cursor-agent` を打つ。off なら setup が前に書いた宣言を消す |

宣言の `version` には `latest` でなく版そのもの（`2026.11.05-86047df` の形）を書く。mise が知る版は最新の 1 つだけ（Cursor は版の
一覧を出さず、mise は公式のインストーラから今の版を読む）なので、`latest` を宣言すると、最新の版が遅延（`minimum_release_age`。
既定 9d）の中にある間は候補が 0 になり、どのディレクトリの素の `mise install` も終了コード 1 で落ちる（Cursor はおおむね 1〜3 日
おきに出すので、9d を過ぎた最新の版がある日はほとんど来ない）。版を指した宣言なら、mise は遅延を見ない。

版は `setup --update` のたびに、次の順で決める。

1. `claude` と同じ遅延（1d。上書き中は上限）で `mise latest cursor-agent` が出す版（遅延を過ぎた一番新しい版）
2. 無ければ今の宣言の版（版の形のときだけ）。それも無ければ、入っている一番新しい版（`mise latest --installed cursor-agent`。前の作りで
   入れた版もここで拾う）
3. どれも無ければ宣言を書かず、[警告のまとめ](#途中の警告のまとめ)に出す（版を指していない宣言が残っていれば消す。次の `--update` で入る）

版として書くのは、数字で始まる形（`^[0-9][0-9A-Za-z._+-]*$`）だけ。`latest` のような語は使わない（`latest` の宣言に戻すと、上の
失敗に戻る）。

決めた版を宣言に書いてから `mise install cursor-agent` を打つ（版を指すので遅延の env は付けない。`postinstall` も宣言から効く）。
install が落ちたら宣言を前の中身に戻し（無かったなら消し）、警告する。`mise upgrade cursor-agent` は使わない（上げるのは宣言の版を
書き換えること）。

- **新しい版は、出てから 1d を過ぎた後の `--update` で入る。** 版の日付は日までなので、遅延はその日の終わりから数える（1d なら
  10/22 の版は 10/23 の終わりから）。急ぐときは[期間付きの上書き](#遅延-minimum_release_age-を期間付きで緩める)を足す（ほかの mise の
  道具にも効く）
- **宣言は手で直さない。** 1 行目に印（`# dotfiles-managed: nix/scripts/bootstrap-mise.sh`）があり、次の `--update` で書き直す
  （版を `latest` のような語に書き換えても使わず、入っている版で書き直す）。印の無いファイルや symlink を同じ場所に置くと、setup は
  それを手で置いたものとして書き換えず、cursor-agent も入れない（警告が出る）
- 上げた後の古い版は、`dotfiles.cleanup.enable`（既定 true）のマシンなら週 1 回の掃除（[前述](#使わなくなったデータの定期削除)）の
  `mise prune` が消す（宣言の版は残る）
- 宣言の名前（`dotfiles-cursor-agent.toml`）が前の home-manager の宣言（`cursor-agent.toml`）と違うのは、home-manager の古い世代へ
  戻したとき、その世代の symlink がこの普通のファイルにぶつかって activate が止まらないようにするため。mise は global の conf.d を
  名前の順に読み、同じツールの宣言は後ろのファイルが勝つので、古い世代の `latest` の宣言が並んでも版の宣言が勝つ
- **`mise use -g cursor-agent` は打たない。** `config.toml` の宣言は conf.d より強く、まるごと置き換わる。`bin_path` が
  registry の `dist-package` に戻り、配布物に同梱の `rg` と `node` が PATH の先頭に並ぶ（`rg` は Nix の ripgrep より先に
  来る）。打ってしまったら `config.toml` の `[tools]` から消す（setup の「残りの手作業」にも出る）
- hash の固定は無い（Cursor は checksum を出しておらず、global の tool は `mise lock --global` を打たないと lockfile にも
  残らない）。信頼の置き場所は `downloads.cursor.com` の TLS
- コマンドは `cursor-agent` だけ（公式のインストーラが張る `agent` は無い）。公式のインストーラで入れたことがある PC は
  `~/.local/bin/{agent,cursor-agent}` と `~/.local/share/cursor-agent` を消す（PATH では mise の方が先に来るが、紛らわしい）

#### off のホスト（既定）

- mise の宣言を置かない（setup が前に書いた宣言は消す）。mise は cursor-agent を知らず、素の `mise install` も触らない
- 前の作り（全ホストに `latest` の宣言を置いていた）から移ったマシンでは、`switch` が `~/.config/mise/conf.d/cursor-agent.toml`
  （home-manager の symlink）を外す
- 入っている版は消さない。`dotfiles.cleanup.enable`（既定 true）のマシンなら、週 1 回の掃除の `mise prune` が消す（宣言の無い道具の版は
  消す対象に入る。掃除を切ったマシンでは残る）。残っている間は setup の出力に 1 行出る。今すぐ消すなら:

  ```sh
  mise uninstall --all cursor-agent
  ```

### Antigravity (`agy`) の設定と導入

Google の Antigravity CLI（`agy`）は、リリースの頻度が `flake.lock` の更新周期に合わないため、
`bootstrap-mise.sh` が `aqua:google-antigravity/antigravity-cli` を既定より短い猶予（1d。cursor-agent と同じ）で `mise use -g` する。
既定（`minimum`）では入れず、ホストで `dotfiles.agy.enable = true` を指定したマシンだけに入れる。

- 宣言的な設定は `home/modules/agy.nix` が `~/.gemini/` に配置し、`dotfiles.claude.enable = false` のホストでも単独で動く:
  - `~/.gemini/AGENTS.md`: `files/agents/head/linux-agy.md` + `files/agents/INSTRUCTIONS.md` (`agy` 展開) (+ タスク管理節: `devTracker` なら `INSTRUCTIONS.dev-tracker.md`、それ以外で `ccPages` なら `INSTRUCTIONS.cc-pages-tracker.md`)。24,000 bytes 上限をビルド時に検証する
  - `~/.gemini/config/skills/`: 公開 skill（`metadata.pjp-targets` と無効一覧で選別し、`agent-render.nix` が build のときに `pjp-render` で実体ビルド展開）と `hc` skill、superpowers の skill（[後述](#superpowers-を-agycodex-に配る)）
  - `~/.gemini/antigravity-cli/hooks/` と `statusline-command.sh`: hook の入口 (`bash-hooks.sh`) と agy の入力・答えの直し方 (`agy-hooks.sh`)・7 つの guard スクリプト（`public-vocab-guard.sh` も）・念押しの hook 5 つ (`pr-assignee-nudge.sh`・`video-offer-nudge.sh`・`lang-nudge.sh`・`run-through-nudge.sh`・`ntn-auth-nudge.sh`)・statusLine スクリプト
  - `agy-git`: `GIT_CONFIG_*` を渡して `agy` を起動するラッパー。fish の abbr / bash の alias の `a`・`agy-selector` は `agent-selector agy` を呼ぶ（既定で `agy-git --model gemini-4-neon-high --dangerously-skip-permissions`）
- 実行時に書き換わる領域と private 配布は setup の bootstrap スクリプトが部分管理する:
  - `bootstrap-agy-skills.sh` (order 55): `agent-skills-private` (旧 `claude-skills`) の `skills/` を `agy` 向けに実体展開（無効 skill・非対象除外、旧 symlink の安全な移行・掃除）と `rules/*.md` の条件展開＋Antigravity 形式変換 (`trigger: glob` + クォート付き `globs:` / `trigger: always_on`)・削除分掃除
  - `bootstrap-agy-hooks.sh` (order 50): `~/.gemini/config/hooks.json` の `dotfiles-*` キーのみ部分管理（他キーと順序を維持、変更時のみ退避）。guard と念押しはキー `dotfiles-hooks` 1 つに、`PreToolUse`・`PostToolUse`・`PreInvocation` の入口（`bash-hooks.sh <event> agy`）を 1 件ずつ登録する。agy は合う hook を 1 本ずつ順に起こすので、1 本ずつ登録すると hook の数だけ待つ（dotfiles-private の ADR 176）。agy はキーの名前の順に流すので、`dotfiles-ask-reason` の後ろ、`dotfiles-op-reason` の前に流れる。`dotfiles-compact-guard` は `pjp hub compact-guard pre-invocation` / `stop`（timeout 10）を登録し、全会話の早期警告（残量 `<= 25%` または未取得時 `>= 300k` tokens、`metadata.user_markdown` 付き）・反復崩壊ブレーキ（同一行 3 連続および行内同一フレーズ 4 連続・計 40 字以上で強制停止）・ターン間ループ 2 段階介入（同一ツール 5 連続・2 ステップ周期 4 周期・類似応答 4 連続で Stage 1 注入、さらに 3 ステップ継続で Stage 2 強制停止）と、ハブ（`~/o`・`~/h` かつ `ORCA_TERMINAL_HANDLE` / `HC_TERMINAL_ID`）での `Stop` 後自動 `/compact` 送信、および hc 子エージェントの異常停止時の親ハブ即座通知を行う。`statusline-command.sh` が残量 % を `${XDG_STATE_HOME:-~/.local/state}/pjp/agy-context/<session_id>.json` へ控えて連携する。`dotfiles-child-watch` は `pjp hub child-watch stop`（timeout 10）を登録し、`~/h` ハブで未片付けの `live` な子がいるときだけハブ端末ごとに 1 本の切り離し裏監視 (`pjp hub child-watch watch`) を起こして子の完了・停止遷移を順向き `hc get` で検知し、ハブの idle 後にローカル `hc send` で起こす（dotfiles-private の ADR 189）
- guard は、Claude Code の guard の判定をそのまま使い、入口が入力の形（`run_command` の `CommandLine`・書き込みの道具のパス）を直して流し、最初に止めた guard のわけを返す（[フックの登録](#フックの登録冪等更新時も毎回走る)の入口と同じく、1 本が落ちても・遅くても、ほかの guard の「止める」は返る）。`run_command` の `Cwd`（コマンドが走る dir）が在る dir なら、それを guard の cwd にする（`git push` の押す先を読む guard が、その dir の repo を見る）。[public 語彙の関門](#public-な-repo-へ出す前に業務や-private-の語を確かめるフック)（`public-vocab-guard.sh`）も `run_command` で流す
- 念押しの hook（nudge）は、Claude Code の念押し（[解説動画](#解説動画を作る場面を知らせるフック)・[assignee](#pr-に-gh-の認証ユーザーを-assignee-で付けさせるフック)・[言語の skill](#作り始め依存を足すコマンドで読む-skill-を知らせるフック)・[走り切り](#方針を承認したら-pr-まで走り切らせるフック)・[Notion の認証](#素の-ntn-と-ntn-の認証の失敗で-notion-の認証の決まりを知らせるフック)）の判定をそのまま使い、入口が入力の形を直して流す（判定は二重に持たない）。
  agy の PostToolUse には、Claude Code の `additionalContext` に当たる、文脈に文を差し込む口が無い（出力は道具の結果を差し替える `overwriteResult` だけ）。
  そこで道具の結果は書き換えず、2 段で渡す:
  1. PostToolUse: 入口が念押しの文を会話ごとの控え（`<artifactDirectoryPath>/scratch/dotfiles-nudge.jsonl`）に 1 行ずつ足す
  2. PreInvocation: 次にモデルを呼ぶ前に控えを取り出して消し、同じ文を 1 回にまとめて `injectSteps` の `systemMessage` で差し込む（控えが無ければすぐ抜ける）

  | 念押し | agy での置き方 | 差がある所 |
  | --- | --- | --- |
  | pr-assignee（assignee なしで PR を作った） | PostToolUse（`run_command`） | なし |
  | video-offer（PR を作った・設計を書き出した） | PostToolUse（`run_command`・`write_file`・`write_to_file`） | `write_file`・`write_to_file` は `Overwrite`・`Append` の無い書き込みを「新しく作った」と読む |
  | lang（作り始め・依存を足すコマンド） | PostToolUse（`run_command`。打つ前の入力に直して流す） | agy の PreToolUse にも差し込む口が無いので、**コマンドを打った後**の知らせになる |
  | ntn-auth（素の `ntn` を打つ前・出力に ntn の認証の失敗） | PostToolUse（`run_command` で 2 回。1 回は打つ前の入力に直して流す） | 打つ前の知らせは lang と同じく**コマンドを打った後**になる。agy は 0 以外で終わったコマンドも PostToolUse に渡し、失敗は `error` に来るので、Claude Code の PostToolUseFailure に当たるものは要らない |
  | run-through（superpowers の skill を読んだ直後） | PostToolUse（`read_file`・`view_file`） | agy に Skill tool は無く、skill の `SKILL.md` を `read_file`（agy 1.5.27 で確かめた）か `view_file` で読む。入口は `~/.gemini/config/skills/<名前>/SKILL.md` を頭から（`StartLine` が無いか 1 以下）読んだものを Skill に直す。人が `/<名前>` で呼んだ skill は本文が直に入り道具の呼び出しが無いので、知らせない（Claude Code で人が `/superpowers:…` と打ったときと同じ） |

  skill の有る無しは `~/.gemini/config/skills` で見る（skill が無いマシンでは黙る）。文の中の Claude Code 固有の言い方（`Skill tool` など）は、入口が渡す `PJP_HOOK_AGENT=agy` で外す
  - `bootstrap-agy-keybindings.sh` (order 50): `~/.gemini/antigravity-cli/keybindings.json` の `prompt.submit_alternate = ["ctrl+enter", "alt+m"]` のみ部分管理（他キーと順序を維持、変更時のみ退避）
  - `bootstrap-agy-settings.sh` (order 50): `~/.gemini/antigravity-cli/settings.json` の `statusLine` と `trustedWorkspaces`（`pjp mq` 専用ワーカーディレクトリ 1 件の追記）を部分管理（他キー・既存エントリと順序を維持、変更時のみ退避、`0600`、`trustedWorkspaces` が配列以外ならエラー終了）

### Codex CLI の設定と導入

OpenAI の Codex CLI（`codex`）は `home/modules/packages.nix` が `nix/pkgs/codex` を入れ、宣言的な設定一式は `home/modules/codex.nix` が `~/.codex/` に配置する（`dotfiles.codex.enable = true`、`dotfiles.claude.enable = false` のホストでも単独で動く）。

- `codex` の package: nixpkgs の `codex` は使わず、公式の GitHub の release（`openai/codex` の tag `rust-v<版>`）の
  `codex-package-<target>.tar.gz` を、Windows（`win/codex/Install-Codex.ps1`）と同じ版で入れる。版と target ごとの sha256 は
  `nix/pkgs/codex/releases.json` の 1 か所（Windows と CI の `nix/scripts/check-codex-version.sh` も読む）。package の形
  （`bin/`・同梱の rg の `codex-path/`・`codex-resources/`・`codex-package.json`）のまま `libexec/codex/` に置き、`bin/codex` はその
  `bin/codex` への symlink。codex は実体の隣の `codex-package.json` を読んで同梱の rg と helper を使う。store の中なので codex の自己更新は
  出ず、版は releases.json を上げる PR で上げる（上げ方と sigstore での確かめ方は `win/README.md` の
  [Codex CLI の新しい版が出たとき](../win/README.md#codex-cli-の新しい版が出たとき)）。switch せずに試すなら `nix run ./nix#codex -- --version`。
  Linux の声の入力の host（`codex-resources/voice/`）は公式の glibc の動的な build のままなので、NixOS では動かない
- `~/.codex/AGENTS.md`: `files/agents/head/linux-codex.md` + `files/agents/INSTRUCTIONS.md` (`codex` 展開) (+ タスク管理節: `devTracker` なら `INSTRUCTIONS.dev-tracker.md`、それ以外で `ccPages` なら `INSTRUCTIONS.cc-pages-tracker.md`)。32,768 bytes 上限をビルド時に検証する
- `~/.codex/skills/`: 公開 skill（`metadata.pjp-targets` と無効一覧で選別し実体ビルド展開）と `hc` skill、superpowers の skill（[後述](#superpowers-を-agycodex-に配る)）。
  frontmatter に `disable-model-invocation: true` がある skill（Claude Code が自分では呼ばない skill。Codex はこの鍵を読まない）には、`pjp-render` が
  `agents/openai.yaml`（`policy.allow_implicit_invocation: false`。暗黙には呼ばず、`$<名前>` で名指ししたときだけ使う）も書く（`bootstrap-codex-skills.sh` で配る private の skill も同じ）
- `~/.codex/hooks/`: hook の入口 (`bash-hooks.sh`) と Codex の入力・答えの直し方 (`codex-hooks.sh`)、7 つの guard スクリプト（`public-vocab-guard.sh` も）と念押しの hook 5 つ (`pr-assignee-nudge.sh`・`video-offer-nudge.sh`・`lang-nudge.sh`・`run-through-nudge.sh`・`ntn-auth-nudge.sh`)
- `codex-git`: `GIT_CONFIG_*` を渡して `codex` を起動するラッパー。fish の abbr / bash の alias の `x`・`codex-selector` は `agent-selector codex` を呼ぶ（既定で `codex-git -c 'model_reasoning_effort="high"' -m gpt-6.2-astra --dangerously-bypass-approvals-and-sandbox --no-daemon`）
- 実行時に書き換わる領域と private 配布は setup の bootstrap スクリプトが部分管理する:
  - `bootstrap-codex-skills.sh` (order 55): `agent-skills-private` (旧 `claude-skills`) の `skills/` を `codex` 向けに `~/.codex/skills/` へ実体展開
  - `bootstrap-codex-config.sh` (order 50): `~/.codex/config.toml` に `project_doc_fallback_filenames = ["CLAUDE.md"]`、`[tui.keymap.composer]` (`queue = "tab"`, `submit = "enter"`)、および `pjp mq` 専用ワーカーディレクトリ 1 件の `[projects."<path>"]` (`trust_level = "trusted"`) を部分管理（他設定・コメント・CRLF/LF を保持、生成後 `tomllib` 再パース検証、変更時のみ退避）。hc send (herdr の space 間のやり取り・`pjp child send`) は貼り付けて Enter で送るので、Enter は作業中でもすぐ送る submit にしておく (Enter を queue にすると、作業中の Codex には積まれるだけでターンが終わるまで届かない)。Ctrl+Enter は submit に入れない (Windows の herdr-app の上では、改行を含む文を貼ると行の区切りが Ctrl+Enter として届き、1 行ごとに送ってしまうため。Linux も Windows と同じ値にする)。前の値 (`queue = "enter"`, `submit = "ctrl-enter"`・`submit = ["enter", "ctrl-enter"]`) は `--update` で書き換わる
  - `bootstrap-codex-hooks.sh` (order 50): `~/.codex/hooks.json` の `PreToolUse`・`PostToolUse`・`Stop` の dotfiles のコマンド登録のみを部分管理（他設定を保持、変更時のみ退避）。guard と念押しは、event ごとに入口（`bash-hooks.sh <event> codex`）を 1 件だけ登録する（[フックの登録](#フックの登録冪等更新時も毎回走る)の入口と同じ。道具を 1 回使うたびに起きるプログラムが、hook の数だけ増えない）。`Stop` には `~/h` ハブ向け子完了通知監視の `pjp hub child-watch stop --agent codex`（timeout 10・dotfiles-private の ADR 189）を登録する
- guard は、Claude Code の guard の判定をそのまま使い、入口がツール名と引数を直して流す。シェル（`Bash`。古い版の `shell`・`exec_command`・`shell_command` も）は `tool_input.command` を、`tool_input.workdir` が在る dir ならそれを cwd にする。
  ファイルの編集の `apply_patch` は、patch の文（`tool_input.command`。版によって `input`・`patch`・`raw_input`）の `*** Add File:`・`*** Move to:` を Write、`*** Update File:`・`*** Delete File:` を Edit に直し、ファイルごとに guard を流す（どれかが止めれば止める）。
  Codex の matcher は `apply_patch` を `Write`・`Edit` の名でも当てるので、その名で patch が来ても同じに読む。書き先を見る guard（`docs-guard.sh`・`nix-managed-guard.sh`）も `apply_patch` で流し、
  [public 語彙の関門](#public-な-repo-へ出す前に業務や-private-の語を確かめるフック)（`public-vocab-guard.sh`）はシェルで流す
- 念押しの hook（nudge）は、Claude Code の念押しの判定をそのまま使い、入口がツール名・引数・出力の形を直して流す。
  Codex の PreToolUse・PostToolUse は Claude Code と同じく `hookSpecificOutput.additionalContext` で文脈に文を足せるので、Claude Code と同じ event・同じ時に届く:

  | 念押し | Codex での置き方 |
  | --- | --- |
  | pr-assignee | PostToolUse（シェル: `Bash`・`shell`・`exec_command`・`shell_command`） |
  | video-offer | PostToolUse（シェルと `apply_patch`。patch の `*** Add File:` を「新しく作った」と読む） |
  | lang | PreToolUse（シェル） |
  | ntn-auth | PreToolUse と PostToolUse（シェル）。Codex は 0 以外で終わったコマンドも PostToolUse に渡すので、Claude Code の PostToolUseFailure に当たるものは要らない |
  | run-through | PostToolUse（シェル）。Codex に Skill tool は無く、暗黙に選んだ skill は一覧のパスの `SKILL.md` をシェルで開いて読むので、入口はコマンドの中の `<置き場>/skills/<名前>/SKILL.md`（置き場は `~/.codex`・`$CODEX_HOME`・`${CODEX_HOME}` の字か、展開した `${CODEX_HOME:-~/.codex}`）ごとに Skill を作る（`exit_code` が 0 でなければ読めなかったとみる）。人が `$<名前>` で呼んだ skill は本文が直に入り、知らせない |

  skill の有る無しは `${CODEX_HOME:-~/.codex}/skills` で見る。足した hook と中身を変えた hook は、Codex の `/hooks` で信頼すると動く

### superpowers を agy・Codex に配る

Claude Code の superpowers は公式の plugin（[2.1 Claude Code の公式プラグイン](#21-claude-code-の公式プラグイン-手順-41)）で入れる。Antigravity（`agy`）と
Codex CLI には、superpowers（`obra/superpowers`）の skill を、ほかの skill と同じくそのエージェントの skill の置き場
（`~/.gemini/config/skills/<名前>/`・`~/.codex/skills/<名前>/`）に配る（[念押しの run-through](#方針を承認したら-pr-まで走り切らせるフック) の場面も、これで agy・Codex にできる）。

- 版・tag の zip（`https://github.com/obra/superpowers/archive/refs/tags/v<版>.zip`）の SHA-256・配る skill の名前は `nix/pkgs/superpowers/release.json`（Linux と Windows で 1 か所）
- Linux: `nix/pkgs/superpowers` が zip を落とし、zip の comment の commit（`rev`）と `skills/` の下の名前を `release.json` と照らしてから、skill の dir をそのまま `$out/skills/` に写す。`home/modules/agy.nix`・`codex.nix` がそれを skill の置き場に張る（無効 skill に挙げたものは除く）。`~/dotfiles/setup --update`（home-manager switch）で効く
- Windows: runner の手順 `agy-superpowers`・`codex-superpowers`（[`win/README.md`](../win/README.md#superpowers-の-skill-agycodex)）
- skill の本文は書き換えない。upstream の skill は道具に中立に書かれ、`using-superpowers` の `references/antigravity-tools.md`・`codex-tools.md` が読み替えの表（subagent・todo の道具）
- plugin の名前空間は無いので、skill の名前は素の `brainstorming` などになる（skill の中の `superpowers:<名前>` の書き方は、その skill を指す）
- upstream は agy 向けに `agy plugin install https://github.com/obra/superpowers`、Codex CLI 向けに公式の plugin の marketplace（`/plugins`）も用意しているが、
  版を固定できない（Codex は対話の画面でしか入れられない）ので使わない。どちらかで入れると同じ skill が 2 つ並ぶ

版を上げる（手で。依存の更新の拡張 `pjp-dotfiles-deps` は `skip` にして、build の確かめだけ流す）:

1. 公開から 7 日（`nix/release-age.nix` の `minimumReleaseAgeDays`）たった release を選ぶ（`gh api repos/obra/superpowers/releases`）。Claude Code の plugin の版（`claude plugin list`）と揃える
2. zip を落として SHA-256 を計り、`release.json` の `version`・`published`・`rev`（release の tag の commit）・`sha256` を書き換える
3. `nix build ./nix#checks.x86_64-linux.superpowers-skills-test` を流す。skill が増えた・減ったら、build が名前の違いを出すので `skills` を直す

### python3 と uv

nixpkgs の `python3` を `home.packages` に入れ（`home/modules/python.nix`）、uv には自分で入れた python だけを使わせる
（`~/.config/uv/uv.toml` の `python-preference = "only-managed"`。home-manager の `programs.uv` で置き、uv 本体は入れない）
（[設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-10-28-claude-security-plugin-design.md)）。

**なぜ Nix で入れるのか。** Claude Security のプラグイン（[前述](#21-claude-code-の公式プラグイン-手順-41)）が PATH の
`python3`（3.9 以上）を要る。OS の `python3` は版がマシンごとに違い、無い OS もある。
[ADR 001](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/001_home_manager_migration_20260808T163454JST/README.md)
の決定 6 の「言語ランタイムは mise」は、プロジェクトごとに版を切り替えるもの（go / node）の話。`python3` はプロジェクトで
切り替えず道具の前提として使うので、グローバルな CLI と同じく Nix に置く。プロジェクトで版を決めて使う python は、
今までどおり uv か mise で入れる。

**替わるもの。** `~/.nix-profile/bin` は PATH で `/usr/bin` より前に来るので、すべてのシェルと Claude の Bash tool の
`python3`・`python`・`pydoc` が nixpkgs のもの（今の lock では 3.14）になる。

- OS のコマンドは `/usr/bin/python3` を直に指すので替わらない
- apt の `python3-*`（yaml・requests など）は、nixpkgs の python からは見えない。要る script は `/usr/bin/python3` を
  直に指すか、uv で env を作る
- `#!/usr/bin/env python3` の script は手元では 3.14 で動く。版の古い環境でも動かす script は、その版でも確かめる
- claude-skills の Python の script が、python3 が 3.11 未満のときに `nix develop` へ入り直すのも要らなくなる

**uv を only-managed にする理由。** uv は、自分で入れた python が無いと PATH の `python3` で venv を作る。`python3` が
Nix のものになると、venv が `/nix/store` の python に結び付き、nixpkgs を上げて古い python が GC されると動かなくなる。
環境変数（`UV_PYTHON_PREFERENCE`）でなく `uv.toml` に書くのは、switch の後の次の uv から効く（hm-session-vars は
switch の前から続く process の下のシェルに届かない）ことと、プロジェクトの `[tool.uv]` が別の値を選べる（環境変数は
プロジェクトの設定より強く、user の `uv.toml` は弱い）ため。

uv の振る舞いはこう変わる（uv 0.13.0・0.11.3 で確かめた）。

| 操作 | only-managed での振る舞い |
| --- | --- |
| `uv sync`・`uv run`（プロジェクト） | system / Nix の python で作った既存の `.venv` を消し、uv の python で作り直す（`--verbose` に `does not meet the Python preference` と出る）。lock の依存は入れ直すが、手で `uv pip install` したものは消える |
| `uv pip`・activate した env | 既存の env をそのまま使う |
| `uv venv`・新しいプロジェクト | uv の python で作る。版を決めていない（`requires-python` が下限だけで、`.python-version` が無い）と、その uv が知る最新の python（uv 0.13.0 なら 3.15、0.11.3 なら 3.14）を落とす |
| `uv python find` | system / Nix の python で作った `.venv` は選ばない（ほかに無ければエラー） |

- 版を決めるなら、プロジェクトに `.python-version` を置く（`uv python pin 3.13`）。プロジェクトの外の既定は
  `uv python pin --global 3.13`（`~/.config/uv/.python-version` に書く。`uv.toml` は 1 ファイルの symlink なので、隣に書ける）
- uv が落とす python は、汎用の Linux 向けの動的リンクのバイナリ。NixOS では nix-ld が要る（NixOS のマシンは nixos-config で
  有効にしてある。mise の prebuilt のため）

**反映。** `~/dotfiles/setup --update` の switch の直後から、今のシェルでも `python3` が替わる（`~/.nix-profile/bin` は
もう PATH にある。bash で前に `python3` を打っていれば `hash -r`）。`uv.toml` は次の uv から効く。

## ntn (Notion CLI) を Nix で入れる

Notion の CLI `ntn` は nixpkgs に無いので、公式の配布物（`https://ntn.dev/releases/v<版>/ntn-<target>.tar.gz`。Linux は
musl の静的な binary、macOS は署名済みの binary）を、版と system ごとの sha256（隣の `.sha256` の値）で固定して入れる
（`pkgs/ntn/`）。`home/modules/packages.nix` が全ホストに入れ、bash・fish・zsh の
補完も入る。pjp-dev-tracker など Notion へ書く skill が使う。
token の置き場（keychain かファイルか）は[前述](#ntn-notion-cli-の-token-をファイルに置く-keyring)。switch せずに試すなら:

```sh
nix run ./nix#ntn -- --version
```

### `ntn update` では上がらない

store の binary は書き換えられないので、端末で `ntn update` を打つと `error: Cannot write to /nix/store/…/bin/ntn` で
失敗する。続けて出る `curl … | NTN_INSTALL_DIR="$HOME/.local/bin" bash` の案内には従わない（版を固定しない ntn が
`~/.local/bin` に入り、PATH で Nix の ntn より先に来る。[下](#前に手で入れた-ntn-と-setup-の警告)の警告が出る）。上流が新しい版を
出すと、端末で打った ntn が `notice: A new version of ntn is available` と `ntn update` を勧めてくるが、Nix の ntn は dotfiles で
上げる。

依存の更新は、derivation の印（`pkgs/ntn/default.nix` の `version` のすぐ上の `# release-source:` の行）を読んで ntn も確かめ、
公開から 7 日（`release-age.nix` の `minimumReleaseAgeDays`）たった版を、いつもの更新の PR で上げる（`version` と 3 つの
`sha256` を、それぞれの `.sha256` と照らしてから書く）。印の行は、依存の更新が読む形なので文字列を変えない。

| 印の欄 | 意味 |
| --- | --- |
| `latest=` | 最新の版を出す URL（`v0.23.25` の形） |
| `url=` | tar の URL の形。`{version}`・`{target}` は derivation の `version` と、system ごとの塊の `target` |
| `sha256=` | sha256 の在りか（`{url}.sha256`） |
| `series=major` | 0.x でも minor 上げ（0.23 → 0.24）を取る |

印が使えないとき・急ぐときは、手で上げる:

1. 最新の版と、その公開日時を見る。公開から 7 日（`release-age.nix` の `minimumReleaseAgeDays`）たった版にする

   ```sh
   curl -fsSL https://ntn.dev/latest.txt          # v0.23.25 の形
   curl -fsSI https://ntn.dev/releases/v<版>/ntn-x86_64-unknown-linux-musl.tar.gz | grep -i '^last-modified'
   ```

2. 3 つの target の tar を落として各 `.sha256` と照らし（CI は x86_64-linux しか build しないので、ここで 3 つとも確かめる）、
   `pkgs/ntn/default.nix` の `version` と 3 つの `sha256`（`.sha256` の値）を替える

   ```sh
   cd "$(mktemp -d)"
   for t in x86_64-unknown-linux-musl aarch64-unknown-linux-musl aarch64-apple-darwin; do
     curl -fsSLO "https://ntn.dev/releases/v<版>/ntn-${t}.tar.gz"
     curl -fsSLO "https://ntn.dev/releases/v<版>/ntn-${t}.tar.gz.sha256"
     sha256sum -c "ntn-${t}.tar.gz.sha256" && cat "ntn-${t}.tar.gz.sha256"   # macOS は shasum -a 256 -c
   done
   ```

3. build して、install の後の `ntn --version` が版と合うことを見る（check の `ntn-test`。CI は x86_64-linux で build する）

   ```sh
   nix build --no-link -L ./nix#checks.x86_64-linux.ntn-test
   ```

4. PR を出し、merge の後に各マシンで `~/dotfiles/setup --update`

### 前に手で入れた ntn と setup の警告

`curl -fsSL https://ntn.dev | bash` で入れた ntn は、PATH にある `~/.local/bin` か `~/bin` に残る。どちらも PATH で
`~/.nix-profile/bin` より前に来る（`home.sessionPath`）ので、そのままでは Nix の ntn が隠れる。setup の手順
`bootstrap-path-shadow` が、PATH で Nix の ntn より先に Nix のものでない ntn があれば警告し、消すコマンドを出す
（ユーザーのファイルなので消さない。警告のまとめにも載る）。

```text
!! PATH で、Nix の ntn より先に Nix のものでない ntn があります (今のシェルではそちらが使われ、dotfiles が Nix で入れた版は使われません)。
   先に来るもの: /home/<user>/bin/ntn
   Nix の ntn:   /home/<user>/.nix-profile/bin/ntn
   setup は消しません。要らなければ消す (新しいシェルから Nix の ntn が使われる):
     rm /home/<user>/bin/ntn
   npm や mise などの道具で入れたものなら、その道具で外す。
```

消すと、新しいシェルから Nix の ntn が使われる（今の bash で前に `ntn` を打っていれば `hash -r`）。Nix の ntn がまだ PATH に
無いシェル（switch の前から開いているものなど）で流したときは、別の見出しで、Nix の ntn が PATH にあることを `type -a ntn` で
確かめてから消すよう出す。Nix で入れるようにした CLI を前にほかの方法で入れていたことがあれば、
`scripts/bootstrap-path-shadow.sh` の `commands` に足すと同じ警告が出る。

## T3 Code

T3 Code (pingdotgg/t3code) の CLI `t3` と、そのサーバーを常駐させる systemd の user service (`t3code.service`) を、`dotfiles.t3Code.enable = true`
のマシンにだけ入れる (minimum では既定で false。効くのは Linux で `claude.enable` も true のマシン。dotfiles-private の ADR 091
(`docs/adr/091_t3_code_opt_in_*`))。Windows の desktop app は Windows の runner が入れる (win/README.md の「T3 Code」)。入れるホストは、そのホストの
modules に書く:

```nix
modules = [
  {
    dotfiles.t3Code = {
      enable = true;
      clearClaudeEntrypoint = true;   # クレジットを使う間だけ (win/README.md の「CLAUDE_CODE_ENTRYPOINT」)
    };
  }
];
```

| 置くもの | 置き方 |
| --- | --- |
| `~/.t3/runtime/versions/<版>/` | 公式の配布物 (GitHub の release の `t3-<版>-linux-<arch>.tar.gz`) を `pkgs/t3-code` が版と sha256 で固定して取り、activation が写す (`.install-complete` が版と違うときだけ。公式の installer と同じ置き場所と中身) |
| `~/.local/bin/t3` | t3 の launcher (`exec '<runtime>/t3' "$@"`)。公式の installer が書くものと同じ中身 |
| `~/.config/systemd/user/t3code.service` (と `default.target.wants`) | t3 0.1.11 の `t3 up` が書く unit と同じ文字列。t3 は unit の中身を自分の書くものと比べ、同じなら書き換えない (`t3 up`・`t3 connect` も) |
| `~/.t3/userdata/settings.json` の決めたキー | setup の `bootstrap-t3-code.sh` が合わせる (Claude の home `~/.claude-t3`・新しいスレッドの既定 (Opus 5.5 の effort high・新しい worktree)・`CLAUDE_CODE_ENTRYPOINT`。値は `nix/files/t3-code/managed-settings.json` で Windows と共有。ほかのキーと順は残す) |
| claude のアカウント `t3` | claude-account の既定のアカウントに足す (`claude-t3`・`~/.claude-t3`。[前述](#claude-code-のアカウントを分ける-claude-personal--claude-work)) |

- 配布物は `/lib64/ld-linux-x86-64.so.2` を使う動的リンクの実行ファイル (Bun でまとめたもの。中身を書き換えると壊れうるので patchelf しない)。
  NixOS では `programs.nix-ld.enable = true` が要る。setup が `t3 --version` を打って確かめ、起きなければ知らせる
- service がログインの外でも動くよう、linger を有効にする。herdr-core を入れるホストでは既定で、setup の手順 `linger` が
  `bootstrap-t3-code.sh` より前に有効にする ([後述](#ログアウトしても止めない-linger)。NixOS は nixos-config の `users.users.<名前>.linger = true`)。
  `bootstrap-t3-code.sh` も確かめ、有効でなければ `~/dotfiles/setup --steps linger` を勧める
- 前に `t3 up` が書いた unit・launcher (ふつうのファイル) は、switch が消して dotfiles のものに置き換える
- switch で service が起き直るのは、unit の中身が前の世代と変わったときと、unit が世代に初めて入るとき。初めて入る switch では、中身が前に t3 の
  書いたものと同じでも、home-manager (sd-switch) が新しい unit として起こし直す (`Stopping units: t3code.service` → `Starting units: t3code.service`)。
  起き直ると動いている T3 のスレッドは止まるので、`dotfiles.t3Code.enable` を初めて当てる switch・版を上げる switch は、スレッドが動いていない
  時に当てる
- `~/dotfiles/setup --update` は switch の後に `bootstrap-t3-code.sh` で settings.json のキーを合わせる。switch で起き直った T3 は、合わせる前の
  settings.json を読んでいる。setup がキーを書き換えたと出したら、`systemctl --user restart t3code` で読ませる (これもスレッドを止める)
- unit と `default.target.wants` の link は、名前が `t3code.service` の store のファイルを指す。link の先の名前が unit の名前と違うと、systemd は
  `systemctl --user is-enabled` に `alias` を返し、t3 は service を「not enabled」(`t3 service status` の `needs an update or repair`) と読む
- `claude-account add t3` で前に登録したマシンは、`t3` が既定のアカウントになった後に `claude-account remove t3` を打つと、登録と
  `~/.local/bin/claude-t3` の link だけが外れる (`~/.claude-t3` のログインは残る。打たなくても動く)

### T3 Code の手で打つもの

dotfiles は対話の要るものに触らない。`~/dotfiles/setup --update` の `bootstrap-t3-code.sh` が、足りないものを警告で知らせる:

1. claude-t3 のログイン: 端末で `claude-t3` を起こし、`/login` を打つ (T3 の会話は `~/.claude-t3` の資格情報で動く)
2. T3 Connect: `t3 connect` (device code でサインイン。表示の URL を別の端末で開く) → `systemctl --user restart t3code` → `t3 connect status` の
   `Environment link:` が provisioned になったかを見る (relay の cloudflared は t3 が `~/.t3/tools/` に自分で入れる)
3. 端末どうしのリンク: `t3 pair` (QR か code を、つなぐ側の T3 で読む)

- Windows の T3 Code の app から ssh でこのマシンにつながない (win/README.md の「T3 Code を入れる」)。T3 Connect でつなぐ

### T3 Code の版を上げる

`t3 update` は打たない (unit と launcher が t3 の書いたものに変わり、次の switch で dotfiles の版に戻る)。版は Windows と同じ PR で上げる
(win/README.md の「T3 Code の新しい版が出たとき」):

1. `pkgs/t3-code/default.nix` の `version` と、system ごとの `sha256` (GitHub の release の asset の digest。
   `gh api repos/pingdotgg/t3code/releases/tags/v<版> --jq '.assets[] | select(.name | startswith("t3-")) | [.name, .digest] | @tsv'`) を変える
2. t3 の書く unit が変わっていないかを、新しい版の `t3 up` が書くもの (別の HOME で打つ) と `home/modules/t3-code.nix` の `unit` を見比べる。変わって
   いれば `unit` と `tests/t3-code.nix` を合わせる
3. merge の後、`~/dotfiles/setup --update` で新しい runtime が入り、service は新しい launcher で起き直す。続けて `t3 service install` を打ち、t3 の
   状態 (`~/.t3/runtime/service-state.json`) を新しい版に揃える (`t3 service status` の `Status: installed · t3@<版>` で確かめる。setup も知らせる)

## ハブと子の道具 (pjp-tools)

herdr-app と hc の集約ハブと、ハブが立てる子の道具 (`pjp hub`・`pjp child`・`pjp mark`・`pjp pack`)・merge と release の中央調停
(`pjp mq`。[下](#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq))・skill と共通指示の条件ブロックの render (`pjp render`)・性能レベルから model と effort を引く `pjp agent level`
([下](#性能レベルの対応表-pjp-agent-level)) と入口 `pjp` は、公開の `nix/pkgs/pjp-tools/` (Rust の workspace) にある (claude-skills から移した。dotfiles-private の
ADR 124。中身は [`nix/pkgs/pjp-tools/README.md`](pkgs/pjp-tools/README.md))。Linux は Nix の package (`home/modules/pjp-tools.nix`) を、hc が
入るホスト (`dotfiles.herdrCore.enable`。子が動く所と Linux のハブ)・agent-skills-private の道具を使うホスト (`dotfiles.privateSkills.enable`)・
エージェント (Claude Code・agy・Codex) のどれかを使うホスト (setup の skill の手順が `pjp render` で render する) に入れる。Windows は runner の手順 `pjp-tools` が Release の exe を置く ([`win/README.md`「ハブと子の道具 (pjp-tools)」](../win/README.md#ハブと子の道具-pjp-tools))。

- 入口は公開の `pjp` の 1 つだけ (ホストによって `pjp` の中身を変えない)。`pjp hub|child|mark|pack|render|mq|agent …` は同じディレクトリの `pjp-<道具>` を
  起こし、ほかの `pjp …` (`pjp ticket` など・`--build`・`--supervise`) は claude-skills の shim `pjp-skills` (PATH → `$CARGO_HOME/bin` →
  `~/.cargo/bin`。[次の節](#claude-skills-の-rust-の道具-shim-の-pjp)) にそのまま渡す。`pjp-skills` が無いホストでは「private な claude-skills の
  道具で、このホストには入っていません」と出して終了コード 127。`pjp-<道具>` が無いときも 127 (入口は自分で終えるときに 2 を使わない。
  Claude Code の hook は 2 を「止める」と読み、ハブの guard の hook は入口から打つ)
- 公開の道具は private な足し分を前提にしない。足し分 (`pjp-skills`・`~/.claude/skills/pjp-hc-hub-private/`) があるときだけ、その案内
  (`pjp hub hello` の label の行のチケットの ID の案内など) を出す
- 確かめる: `pjp --version` (版・Release の key (Linux の Nix の build は空)・`pjp-skills` の場所の 3 行)。試験は flake の checks の
  `pjp-tools-test` (試験を外した package を `doCheck = true` に戻した build の中で cargo test)・`pjp-tools-lint` (fmt と clippy)。直すときは `nix develop ./nix#pjp-tools`
- 本物の hc で試すときは、ユーザーの core と herdr-app に触らない: `HC_TERMINAL_ID`・`HC_SCOPE`・`HC_TERMINAL_SOCKET` を外し、自分専用の `HC_SESSION` と
  一時の `HOME`・`XDG_*` で `hc server start` した core に、偽の claude (引数を控えて sleep する script) を PATH の先頭に置いて試す
  (`XDG_RUNTIME_DIR` は socket のために短いパス)。終わったら `hc server stop`

```sh
nix run ./nix#pjp-tools -- --version      # switch せずに試す
cd nix/pkgs/pjp-tools && nix develop ../..#pjp-tools --command cargo test --workspace
```

### 性能レベルの対応表 (pjp agent level)

エージェントを起こす強さは、CLI によらない 4 段の性能レベル（弱い順に `L1`〜`L4`。既定は `L2`）で決め、CLI ごとの model と effort は対応表から
引く。正本は [`agent-levels.toml`](pkgs/pjp-tools/crates/pjp-core/assets/agent-levels.toml) で、`pjp` に埋め込む。どの作業をどのレベルにするかは
[子の運用ルール](#子の運用ルールの既定-child-rulesmd)が決める。

```sh
pjp agent level                  # 全部の組（1 行に、レベル・CLI・model・effort）
pjp agent level L3 --cli agy     # 1 組だけ（3 でもよい）
pjp agent level --json           # 道具で読む形
```

レベルだけを書けば、起こす CLI の列から model と effort が引かれる。

| 書く所 | 書き方 |
| --- | --- |
| 子を立てる・立て直す（`pjp child new`・`restart`） | `--level L3`（`--model`・`--effort` とは一緒に渡せない） |
| `pjp mq` の release 専用ワーカー（[`[release.worker]`](#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq)） | `level = "L2"`（同じ表に `model`・`effort` は書けない） |

- 1 台の PC だけ表を替えるときは、`~/.config/pjp/hub.toml` に、替える組だけを model と effort の両方で書く。道具を作り直さず、次の 1 回から効く

  ```toml
  [levels.L3]
  claude = { model = "claude-opus-5-6", effort = "xhigh" }
  ```

- `child-rules.md` の表は、人と AI が読むための写し。手で直しても道具には効かない（上書きがあれば、`pjp child rules` が効いている表を出す）
- `agy` の model は名前が effort を含む。`hub.toml` の `max_effort` の上限などで effort が下がるときは、名前も同じ水準に替えて起こす
  （`gemini-4-neon-xhigh` → `gemini-4-neon-high`）
- 表を変えるのは、正本と `child-rules.md` の表を一緒に直す PR で。2 つが同じかと、`L2` の model が agent-selector の既定と同じかは、試験が見る
- わけは dotfiles-private の ADR 191 の §10（`docs/adr/191_*`）

### 子の運用ルールの既定 (child-rules.md)

ハブの会話が子を立てる前に読むルール（作業ごとの性能レベルの選び方・CLI・アカウント・マシンの既定）は、PC ごとに書き換えてよい
`~/.config/pjp/child-rules.md` にある。その既定を repo の 1 ファイル
（[`child-rules.md`](pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md)）に置き、setup の `bootstrap-child-rules` と Windows の runner の
手順 `child-rules` が `pjp child rules sync` で配る。前に配った版・repo の既定・手元の 3 つを比べて決める。

| 前に配ってから | すること |
| --- | --- |
| 手元にファイルが無い | 既定を置く |
| どちらも変わっていない・同じ中身 | 何もしない |
| repo の既定だけが変わった | 既定で書き換える |
| 手元だけが変わった | 何もしない（手元の変更を残す） |
| 両方が変わった・配った記録が無いのに中身が違う | 衝突。何も書かずに差分を出し、どちらを取り込むかを聞く |

```sh
pjp child rules                       # 今のルールを読む
pjp child rules sync --dry-run        # することを見る（書かない）
pjp child rules sync --force          # 既定を取り込む（手元は child-rules.md.dotfiles-bak-<日時> に退避）
pjp child rules sync --accept-local   # 手元を残す・手でマージした後に、今の既定を反映済みにする
```

- 衝突のときに出るコマンドは、そのまま打てる形にしてある（入っている `pjp` に埋めた既定と checkout の既定が違うと、`--source` が付く）
- `--force` は、手元だけを変えたファイルも既定に戻す。ルールを使わないなら、消さずに空にする（消すと、次の setup がまた置く）
- 既定を変えるのは repo のファイルを直す PR で。`pjp` にも同じファイルを埋めているので、直すと `pjp-tools` の Release も作り直しになる
- 配った記録（前の版の SHA-256 と本文）は `~/.local/state/pjp/child-rules-sync/`。`hub.toml` はマシンごとの設定なので配らない
- わけは dotfiles-private の ADR 171（`docs/adr/171_*`）・ADR 190（`docs/adr/190_*`）

### 切り離した会話の起動を待つ (pjp hub handoff-wait)

ハブの話題を新しいハブの会話へ切り離す（handoff）とき、新しい worktree で初めて起きたエージェントは、フォルダを信頼するかの確認で止まる。
`pjp hub handoff-wait` は、その端末が現れて動き出すのを待ち、この確認だけを 1 回だけ承認する。

```sh
pjp hub handoff-wait --dir <handoff の worktree の絶対パス> --cli claude|agy|codex [--timeout 30] [--json]
```

| `status` | 意味 | 呼んだ側がすること |
| --- | --- | --- |
| `ready` | エージェントが動き出した | 切り離してよい |
| `other_prompt` | 信頼の確認と読み切れない確認の画面で止まっている。その画面には答えていない | `screen`（画面の末尾）をユーザーに見せ、その端末で答えてもらう |
| `timeout` | 時間内に、端末が現れないか、動き出さなかった | `screen` と状態を見せ、その端末を見てもらう |
| `exited` | 端末かエージェントが終わった | `screen` にわけがあれば直し、起こし直す |

- どの `status` も終了コード 0。`hc` が無い・落ちたら 1、引数の誤りは 2
- 設定ファイル（agy の `trustedWorkspaces` など）は書き換えない。`hc read` で画面を読み、`hc keys` で人と同じように答える。Claude Code は
  「No, exit」を選んだ形で始まるので、カーソルが Yes に移ったのを画面で見てから Enter を押す
- 承認した信頼は、各 CLI が自分の設定に残す。agy はフォルダごと、Claude Code と Codex は git の main の repo ごと（worktree で承認すると、元の repo と
  ほかの worktree にも効く）。渡すのは、自分で切った handoff の worktree だけにする
- 確認の文言は CLI の版で変わる。版を上げた後に、信頼の確認が `other_prompt` で返るようになったら、その画面を
  `pkgs/pjp-tools/crates/pjp-hc-hub/src/handoff_wait/screens.rs` の見本に足し、`dialog.rs` に文言を足す
- わけは dotfiles-private の ADR 194（`docs/adr/194_*`）

### PR の merge と release を 1 本ずつ進める (pjp mq)

並列の会話が同じ repo の PR の merge と release を同時に頼まれると、release の途中（版上げ PR が開いてからタグが付くまで）に別の PR が
入り、版上げ PR の作り直しや二重の release が起きる。`pjp mq` があるホストでは、会話は自分で merge・release せずに、ユーザーの承認を
`pjp mq submit` で出し、`pjp mq wait` で知らせを待つ。道具は GitHub の今を読み、1 手ずつ進める。

```text
会話 A: 12 の merge と release を承認 ─┐
                                       ├→ #12 を merge → #13 を merge → 続く依頼を待つ → release は 1 回
会話 B: 13 の merge と release を承認 ─┘                         → A と B の両方に「出た」と知らせる
```

- **merge**: 承認の順に 1 本ずつ。check を待つ PR は、後ろの進められる PR が追い越す。merge するのは承認したときの head のままの PR だけで、
  後から push された PR は聞き直しになる。競合した・check が落ちた PR はすぐ会話に返し、ほかを待たせない
  <!-- dotfiles-ref.LINT.IfChange(mq-up-to-date) -->
- **最新 base 追従ガード（`[merge]` の `require_up_to_date`・`auto_update_branch`・`max_update_branch_attempts`）**: テキスト衝突が無いまま先行 merge された他 PR との組み合わせで `main` 事後 CI が壊れる「論理コンフリクト」を防ぐため、組み込み既定で `require_up_to_date = true`・`auto_update_branch = true`・`max_update_branch_attempts = 3`（1〜20）を有効にする（個別 repo の `.pjp/mq.toml` や完全一致 `[[defaults]]` で `false` を書いて外せる。手元キャップは `require_up_to_date` が `true` 強制のみ・`auto_update_branch` が `false` のみ・`max_update_branch_attempts` が小さい値のみ効く）。
  - `observe` は GitHub の `mergeStateStatus == BEHIND` だけに依存せず、PR の `headRefOid` が `base` branch 先端を含むかを GraphQL `compare` で直接判定する
  - `mode = "mechanical"` かつ `require_up_to_date = true` かつ `auto_update_branch = true` で、未追従・競合無し・非 draft・非 fork（`isCrossRepository == false`）・レビュー OK・作成者許可 OK の通常 PR に対し、`PUT /repos/{owner}/{repo}/pulls/{pr}/update-branch` を `expected_head_sha` つきで自動実行する（`mode = "delegate"` / `"shadow"` や `auto_update_branch = false`・fork PR は自動更新せず `needs-fix` で元会話へ返し、`shadow` では監査ログへ控える。版上げ PR・bot release PR は `[release]` 側の既存設計を維持する）
  - 実行後の新 `head` は、① 2 親の merge commit であること（`parents.totalCount == 2`）・② 第 1 親が承認済み `head`（または直前の検証済み自動追従 `head`）であること・③ 第 2 親が `base` branch 履歴上の commit であること・④ 非 fork かつ承認時刻以降に `HEAD_REF_FORCE_PUSHED_EVENT` が無いこと、の 4 条件をすべて検証できた場合のみ承認を引き継ぐ（1 つでも満たさなければ `stale-approval` (21) で止める）
  - 反映待ち（60 秒）と新 `head` 観測後の CI 登録ラグ猶予（30 秒、`allow_no_checks = true` でも即通過させない）を経て全必須 check 合格後に `--match-head-commit <新 head>` で merge する。競合（HTTP 422 等）は遮断器を誤発火させず `needs-fix`、回数上限超過は `escalated` で元会話へ返す
  <!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml:mq-up-to-date, nix/pkgs/pjp-tools/crates/pjp-mq/src/decide.rs:mq-up-to-date) -->
- **CI の待ち方**: merge と機械の release は、見る commit の check が全部通り、Actions の run も全部済むまで待つ。見る commit は、merge なら PR の head、
  release なら既定の branch の先頭（同じ tree の近道が使えるときは、版上げ PR の head と第 1 親）。run も見るのは、順番待ち（`concurrency`）の run が、
  job を出すまで check に現れず、GitHub の check のまとめ（`statusCheckRollup`）では、先に済んだ check だけで通って見えるため
  <!-- dotfiles-ref.LINT.IfChange(mq-run-states) -->
  - check に現れない run は、`<workflow> / 順番待ち` のような名前の check 1 つとして数える（ほかに `実行中`・`取り消し`・`承認待ち`・`失敗`）。job を出さずに
    終わった run（始まる前の取り消し・workflow の誤り）は、落ちた check と同じに扱う
  <!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/observe.rs:mq-run-states, nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml:mq-run-states) -->
  - 数えるのは、GitHub が commit の合否に入れるイベント（`push`・`pull_request` など）の run だけ。`schedule`・`workflow_run`・`workflow_dispatch` などの
    run と、Actions でない app の check suite は待たない。`pull_request_target` の run は、済むのを待つだけで、job を出さずに終わっても落ちたとはみない
    （workflow が base の側のものなので）
  <!-- dotfiles-ref.LINT.IfChange(mq-head-runs-secs) -->
  - 既定の branch の先頭は、できてから 60 秒は、run がまだ並びきっていないとみて待つ
  <!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/decide.rs:mq-head-runs-secs) -->
  - check か run が 100 件を超えて全部は読めなければ、通さずに会話へ返す。いつまでも済まない run は、承認の期限まで待って知らせる
<!-- dotfiles-ref.LINT.IfChange(mq-release-rules) -->
- **release**: 「まとめて出す」（`submit release`）は、続く依頼が 60 秒無ければ、最新の main で 1 回だけ出す。check を待つ承認済みの PR が
  あれば最初の merge（前に merge した PR なら依頼）から 15 分まで待つ（`pjp mq flush` で待たずに出す）。「単独で今すぐ出す」（`--mode now`）は
  すぐ出し、済むまで後から承認された PR を merge しない。出たかは、版のタグ（既定の接頭辞 `v`、`v1.2.3` の形）が依頼の PR を全部含むかで見る
  （`release_workflow` の指定があればその完了も確かめる）
- **release の途中と機械化**: 版上げ PR（branch が `release/…`・`chore/release-…` か、変更ファイルすべてが `bump_pr_patterns`（既定 `VERSION`）に一致する PR）が
  開いている間は、ほかの merge を止める。**防御 1（常時有効・fail-closed）**として、版上げ PR・bot release PR の判定は同一 repo からの PR
  （`isCrossRepository == false`）のみを対象とし、外部 fork PR や観測不能な PR は無視する（外部 fork PR による乗っ取り merge・不正タグ打刻・
  `gate_bump_pr` DoS を遮断）。`strategy` に応じて、`tag`（注釈つきタグ作成）・`release-pr-bot`（`bot_pr_authors` 一致を必須とし、
  `bot_pr_labels` も非空なら両方一致する同一 repo の bot PR の自動 merge）・`workflow-dispatch`（`workflow` / `workflow_ref` の 1 回起動）・
  `bump-pr` の後半（`bump_pr_auto_merge = true` で変更ファイルが `bump_pr_patterns` のみなら自動 merge し、merge commit と版上げ PR head の
  tree が一致し第 1 親の CI も通っていれば `skip_main_ci_on_same_tree` で main CI 二重待ちを省いてタグ作成）を機械で実行する。
  **防御 2（ゼロトラスト許可リスト）**として、`[merge].allowed_pr_authors`・`[release].allowed_pr_authors`（省略＝無制限、`[]`＝全員拒否、
  ASCII 小文字正規化、`[bot]` 付き可。`[[defaults]]` の広域・完全一致と手元キャップの両方で指定でき、手元では無制限→制限と積集合の厳格化のみ）で
  反応する PR 作成者を限定できる（`[merge].allowed_pr_authors` 外または作成者不明の PR は `mode = "mechanical"` で機械 merge せず `escalated` で
  元会話へ返し、`[release].allowed_pr_authors` 外の PR は版上げ PR・bot release PR として認識しない）。初回 release・major 上げ・pre-release・
  `--max-level` 超過・想定外ファイル変更は元会話へ返す（`escalated`）。番によらず手で release するときも、
  `pjp mq lease acquire <R> --purpose release` で同じく止められる
<!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml:mq-release-rules, nix/pkgs/pjp-tools/crates/pjp-mq/src/observe.rs:mq-release-rules) -->
<!-- dotfiles-ref.LINT.IfChange(mq-release-worker) -->
- **release 専用ワーカー（`[release.worker]`）**: `strategy = "bump-pr"` で版上げ PR がまだ無いとき、`enabled = true`（既定 `false`・明示オプトイン）かつ
  `release_breaker` が閉じていて日次上限（`daily_limit`・既定 `3`・日本時間の日付境界・`0` は起動不可。当日中の手動リセットは `pjp mq resume <repo>`、確認は `pjp mq status` / `pjp mq doctor <repo>`）未満、かつ `major` 以外の通常範囲なら、
  可視 space（`hc`）または可視 worktree（`orca`）付きで release 専用ワーカーを自動起動する。`backend`（`auto` 既定・`hc`・`orca`）が `auto` のときは
  依頼元・代表会話の `via`（`orca` / `hc`）と実行環境から自動選定し、`hc` では `pjp.role=mq-worker`・`pjp.mq.repo=<slug>` を付けて起動する。
  `hc` バックエンドの起動ディレクトリは既定で **`~/.local/state/pjp/mq/worker`**（`<XDG_STATE_HOME>/pjp/mq/worker` の固定 1 ディレクトリ）に分離し、
  手元 `~/.config/pjp/mq.toml` の `[release.worker].dir`（絶対パスまたは `~/…` のみ許可、repo 側 `.pjp/mq.toml` での指定は設定エラーで拒否）で上書きできる。
  起動時にローカルは `create_dir_all`、リモート（`--on <machine>`）は `hc exec --on <machine>` で自動作成した絶対パスを `app.space_new` の `folder` と
  `hc run --cwd <dir>` の両方へ渡す（`pjp mq doctor <repo>` で解決済み `dir` と由来を確認できる）。
  `hc` バックエンドの `cli`（`claude`/`agy`/`codex`）は、repo の `.pjp/mq.toml` → このホストだけの値 `~/.config/pjp/mq.host.toml` → 手元の共通の
  `~/.config/pjp/mq.toml` → `~/.config/pjp/hub.toml` の `[child].default_cli`（`"inherit"` 以外。`pjp child` と共通）の順に、最初に書いてあるものを使う。
  ワーカーの強さは `level`（[性能レベル](#性能レベルの対応表-pjp-agent-level) `L1`〜`L4`）だけを書けばよく、`model` と `effort` は起こす CLI の列から引く。
  どこにも無ければ `L2`。レベルは CLI によらないので、`cli` と別の所に書いてよい（共通の `mq.toml` に `level`、`mq.host.toml` に `cli` だけ、など）。
  手元の `mq.toml` の `level` は、`effort` と同じく**下げる方だけ**効く（`L2` と書けば、repo の `L3` も `L2` になる。既定の `L2` より上げるなら、
  repo の `.pjp/mq.toml` か `mq.host.toml` に書く）。
  レベルの代わりに `model` と `effort` を直に書いてもよい（`level` と同じ表には書けない）。`model` は `cli` と**組で**決め、同じ `cli` を書いた所の値だけを
  使う（別の `cli` を書いた所の `model` と、`cli` の無い表の `model` は使わない。`"default"`（`--model` なしの CLI 既定モデル）だけは、`cli` の無い表に
  書いても効く）。強い所から見て、最初に `level` か `model` を書いた所で決まり、どこにも無ければ `hub.toml` の `[child.<cli>].model`、それも無ければ `L2` の
  model。使わなかった値のわけは `pjp mq doctor <repo>` に出る。
  `cli` がどこにも無ければ、ワーカーを起こすマシンで `claude` → `agy` → `codex` の順に、入っていてログイン済みの最初の 1 つを探して使う（ログインは印の
  有る無しだけを見て、中身は読まない）。
  `claude` で起こすときのアカウントは `account`（[claude-account の名前](#claude-code-のアカウントを分ける-claude-personal--claude-work)。`claude-work` なら
  `work`。`default` は素の `claude`）で決める。書けるのは手元の設定だけで、`mq.host.toml` → `mq.toml` の `[repos."…"]` → `[[defaults]]`（完全一致 →
  広域）→ トップレベルの順に、最初に書いてあるものを使う（PC ごとに違うので、repo 側 `.pjp/mq.toml` での指定は `dir` と同じく設定エラーで拒否する。子を
  立てるときの `hub.toml` の `default_account` は見ない）。どこにも無ければ、いつも素の `claude`（`~/.claude`）で起こす（`hc` バックエンドのとき。`orca` は下）。
  `[[defaults]]` のほかのキーは `.pjp/mq.toml` の無い repo だけのものだが、`account` は `.pjp/mq.toml` のある repo にも効く（ワーカーが起きるのはそちらだけのため）。
  `claude` は、`cli` で指定しても自動で探しても、起こすマシンで `pjp child new --account` と同じ用意の確かめをしてから、アカウントの環境変数
  （`CLAUDE_CONFIG_DIR`・token・API キー）を外して起こすので、名前付きのアカウントの会話から hc の core を立てていても、そのアカウントは混ざらない。
  使えなければ、ほかのアカウントには替えない（指定した `cli` なら、わけを添えて元の会話へ返し、自動で探すときは次の CLI へ進む）。起こす CLI が
  `claude` でなければ `account` は使わない（わけは `pjp mq doctor <repo>` に出る）。
  初めて使うアカウントは、先に一度起こしてから `setup --update` を流しておく（起動ディレクトリの事前 trust は、もうある `.claude.json` にだけ書く）。
  token を 1Password から読むアカウントは、起こすたびに承認が要るので、人のいないときに起きるワーカーには向かない。
  起こした後にログインが切れていると分かったら（端末がログインを求めて止まる。`codex` は hc に様子を報せないので見分けられない）、端末を片付けて次の
  候補で起こし直す（日次の回数は増やさない。model と effort は、新しい CLI の列から引き直す）。使える CLI が無いときと、指定した `cli` を起こせない・ログインが切れていたとき（ほかの CLI へは移らない）は、わけと、
  元の会話が自分で merge・release を進める手順を添えて `escalated` で返す。版上げ PR を作る前にワーカーの端末が終わっていたとき（CLI がすぐ落ちた・人が閉じた）も、
  期限まで待たずに返す。
  直に書いた `effort`（`low`/`medium`/`high`/`xhigh`/`max`）は、`mq.host.toml` の `cli` で起こすならその値（repo が書いていれば低い方）、ほかは `mq.toml` の
  明示値。別の所の `level` も効くときは低い方で、`agy` の model の名前もその effort に合わせる。どこにも無ければ、`hub.toml` の
  `[child.<cli>].default_effort` → `[child].default_effort` → `L2` の effort（`model` を直に書いたときは `high`）。どれにも `hub.toml` の `max_effort`
  上限キャップと `agy`/`codex` の `max → xhigh` 丸めを適用する（`machine` は任意）。`hub.toml` が構文エラーのときは、
  日次上限や占有札を消費せず fail-closed に `escalated` で元会話へ返して確認を促す。`orca` では登録済み repo に可視 worktree を作成して `claude` で起動する
  （`machine` は Orca の `--environment` に渡す。Orca ではアカウントを選べず、Orca の環境のアカウントで起きる。`account` を書いてあれば、違うアカウントで動かないよう、起こさずに `escalated` で返す。
  アカウントを決めて起こすなら `backend = "hc"` にする）。
  プロンプトには検証済みデータ（repo・既定 branch・PR 番号整数・`max_level`・基準 SemVer タグ・`bump_pr_patterns`）のみを渡し、PR タイトルや本文・`evidence` 生文字列は注入しない。
  ワーカーは版上げ PR 作成と push までを行い、以降の自動 merge・タグ作成は `bump-pr` 後半機械化が引き取る。起動上限超過や起動失敗時は `escalated` で元会話へ返し、自己修正 PR は自動起動しない
<!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml:mq-release-worker) -->
- **release 専用ワーカーの自動片付けと `pjp mq prune`**: 版上げ PR 作成で占有札を外す際（`DropLease`・`lease release`）はワーカーを即削除せず、
  ワーカー情報（端末・space・`space.new` が生成した初期空シェル端末 ID・Orca worktree 等）を per-repo ストア（`workers.json`）へ引き継ぐ。
  release 完了（`released`、`release_workflow` 指定時はその通過後）または `canceled`・`expired`・`withdrawn` の後に、安全ガード付きで端末と
  space（Orca は `--delete-branch`・`--force` 無しの worktree 削除）を自動片付けする（`escalated` / `blocked` で終わったワーカーは調査用に自動削除せず
  残す）。安全ガードとして、active な占有札・`pjp.asking`（Orca は `comment` の `答え待ち: `）・`working`・`blocked`・生きた子端末・端末住所再利用・
  2 タブ以上やユーザー追加ペイン／使用中シェルのある space を保護し、未操作の初期空シェル 1 枚だけを安全に除外して `space.close` する（ログイン切れ交代
  `replace` でも同じ初期空シェル除外を適用）。ただし、紐づく全依頼が明示的に `canceled` で終わっており、かつ占有札なし・非 `working`・非 `blocked`・
  子端末なし等の他安全ガードをすべて満たすワーカーに限り、`pjp.asking` の元の問い文字列を監査ログ（`clear-worker-asking`）に残したうえで自動解除し回収する
  （`escalated` / `blocked` や未キャンセルのワーカーは従来どおり `pjp.asking` 保護を維持する）。過去バージョンや異常終了で残った孤児ワーカーも含め、
  `pjp mq prune [<R>] [--terminal <住所>] [--include-asking] [--dry-run] [--json]` で同じ安全ガード付きの一括・単体片付けができる
  （`--include-asking` 指定時は他安全ガードを維持したまま `pjp.asking` 保護のみを監査ログ付きで解除。未指定で `pjp.asking` 見送りがあれば末尾に案内行を出し、
  `pjp mq cancel` で release 依頼を取り消した際も紐づく生存ワーカーがあれば片付け案内を出す）
<!-- dotfiles-ref.LINT.IfChange(mq-mirror) -->
- **PR ラベル承認ミラーリング（`[mirror]`）**: `enabled = true`（既定 `false`・明示オプトイン。手元設定では `false` への厳格化のみ）のとき、
  ローカルの承認を `<label_prefix>merge`・`<label_prefix>release-train`・`<label_prefix>release-now`（既定の接頭辞 `pjp-mq:`。repo 設定を優先）の
  PR ラベルへ反映し、`cancel`・`MERGED`・`RELEASED`・`CLOSED`・承認失効後は不要な `<label_prefix>*` ラベルを自動削除する。
  別マシンから付与されたラベルは、最新の `LABELED_EVENT` の付与者が `allowed_actors`（空なら GraphQL `viewer.login` 本人のみ。手元は積集合または縮小のみ）に
  一致する通常ユーザーであり、付与後の新 commit push・force push が無く、承認有効期限 (`approval_ttl_seconds`) 内であることを検証できた場合のみ合成承認として
  `decide` に合流させる（`major` は自動実行せず、ローカル依頼がある PR はローカルを優先）。検証不合格のラベルは承認として完全に無視し、重複排除して監査ログへ警告を残す
<!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml:mq-mirror) -->
- **手を動かす会話**: 既定では、道具は merge も release もせず、番の回ってきた会話に占有札つきで知らせる。repo の
  `.pjp/mq.toml` で `merge.mode = "mechanical"` や `release.strategy`（`tag`・`bump-pr`・`release-pr-bot`・`workflow-dispatch`）を指定すると、
  道具が機械で進める。repo 側の設定の見本と既定は
  [`crates/pjp-mq/assets/mq.toml`](pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml)
- **`.pjp/mq.toml` 未配置 repo 向けの既定ルール（`[[defaults]]`）と 3 段階解決**: 手元の `~/.config/pjp/mq.toml`（`schema = 1`）に `[[defaults]]` を書くと、
  `.pjp/mq.toml` を置いていない repo にだけ既定の設定を当てられる（`example-user/*` や `example-org/managed-app` など）。解決は 3 段階で行う:
  1. **土台（Stage 1）**: repo に `.pjp/mq.toml` があるときはその値だけを使い、省略キーを含め `[[defaults]]` は混ぜない（`release.worker.account` だけは除く。空ファイルや非 Blob は設定エラーとして fail-closed に止め、未配置扱いしない）。`.pjp/mq.toml` が無いときだけ、一致した `[[defaults]]` を広域（`owner/*`・`host/owner/*`）→ 完全一致（`owner/repo`・`host/owner/repo`）の具体度順（同じ具体度なら記述順）に組み込み既定へ重ねる
  2. **手元全体の上限（Stage 2）**: トップレベルの `[merge]`・`[release]`・`[mirror]` で安全側に絞る（`tighten` 専用）
  3. **repo 個別の上限（Stage 3）**: `[repos."owner/repo"]` でさらに安全側に絞る（緊急ブレーキ）
- **`[[defaults]]` の 4 層安全弁**:
  1. **パターン制限**: `match` に書けるのは `owner/*`（または `host/owner/*`）と `owner/repo`（または `host/owner/repo`）の 2 種類のみ。`*`・`*/*`・部分ワイルドカード（`owner/app-*`）・空 `match`・1 ルール内での広域と完全一致の混在・空 `visibility = []` はパース時に拒否する
  2. **安全上限**: 広域（`owner/*`）は `merge.mode`・`method`・`approval_ttl_seconds`・`allowed_pr_authors`・`auto_update_branch`・`max_update_branch_attempts`（`require_up_to_date = true` の明示も可）、`release.strategy`（`"none"` / `"ai"` のみ）・`debounce_seconds`・`max_hold_seconds`・`bump_pr_auto_merge`・`skip_main_ci_on_same_tree`・`allowed_pr_authors`、`release.worker` の環境既定（`enabled = false` のままの `cli` / `account` / `level` / `model` / `effort` / `machine` / `daily_limit` / `backend`）だけを許可し、`allow_no_checks`・`advisory_checks`・`require_up_to_date = false`・機械 release は拒否する。完全一致（`owner/repo`）はそれに加えて `allow_no_checks`・`advisory_checks`・`require_up_to_date = false`・機械 `release.strategy` と付随キーまで許可する。`release.worker.enabled = true` と `mirror.*` は完全一致でも拒否し、repo 側の `.pjp/mq.toml` 明示必須を保つ
  3. **fork・公開範囲・除外フィルタ**: `include_forks` の既定は広域ルールが `false`・完全一致ルールが `true`（`is_fork` が観測できないときは安全側＝fork 扱い）。`visibility`（`"public"` / `"private"` / `"internal"`）を指定したルールは公開範囲が観測できないとき不一致に倒し、`exclude` で特定 repo を外せる
  4. **由来の可視化**: `pjp mq doctor <repo>` が `.pjp/mq.toml` の有無（`visibility`・`fork`）・適用/除外された `[[defaults]]`・各項目の由来・手元での厳格化を出す（`submit` の `--ttl` 省略時の既定値も対象 repo の `[[defaults]]` と厳格化上限を反映する）
- **手元設定 `~/.config/pjp/mq.toml` の配布と専用ワーカーディレクトリの事前作成**: Linux の `bootstrap-mq-config.sh`（order 60）と Windows runner の手順 `mq-config`（order 60）が全ホストへ `mq.toml` を配り、あわせて専用ワーカーディレクトリ `~/.local/state/pjp/mq/worker`（`XDG_STATE_HOME` が絶対パスなら `<XDG_STATE_HOME>/pjp/mq/worker`、相対パス・空なら既定へフォールバック）を事前作成する。
  `dotfiles-private` の clone に `pjp/mq.toml` があるホストではそれを正本として配り（Linux は symlink、Windows は記録つきコピー。未編集の既定テンプレートがあれば自動で切り替え、手書き変更があれば上書きせず警告し `--force` で `.dotfiles-bak-<日時>` に退避）、
  `dotfiles-private` にアクセスできないホストでは同梱の既定テンプレート（[`crates/pjp-mq/assets/user-mq.toml`](pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml)）を初期配置して、その後の手元編集を残す。
- **このホストだけのワーカーの値 `~/.config/pjp/mq.host.toml`**: release 専用ワーカーの CLI・アカウント・強さを、共通の `mq.toml` と別の値にしたいホストは、ホストの値に
  書く。`cli` は要る。強さは、書かない（共通の設定に従う）・`level`・`model` と `effort` の両方のどれか（ほかの組は、評価か `dotfiles check` が止める）。
  `account` は、`cli` が `claude` でなくても書ける（`cli = "claude"` を決めている repo のワーカーに効く）。
  書いていないホストは共通の `mq.toml` に従う。

  ```nix
  # dotfiles-private の nix/hosts/<user>@<hostname>.nix の modules
  dotfiles.mq.worker = {
    cli = "claude";                # claude・agy・codex
    account = "work";              # claude で起こすときのアカウント（claude-work）。書かなければ共通の設定に従い、そこにも無ければ素の claude
    level = "L2";                  # L1〜L4。書かなければ共通の設定の level（無ければ L2）
    # level の代わりに直に書くなら、2 つとも:
    # model = "claude-opus-5-6";   # その CLI のモデル（"default" なら CLI の既定）
    # effort = "high";             # low・medium・high・xhigh・max
  };
  ```

  Linux は `~/dotfiles/setup --update` で `bootstrap-mq-config.sh` が張り、Windows は[ホストの値の `[mq.worker]`](../win/README.md#pjp-mq-の手元設定-mqtoml) から runner の
  手順 `mq-config` が書く。宣言を外せば、次の配布で配ったものだけを消す。手で書いた `mq.host.toml` は、宣言の無いホストでは残し、宣言のあるホストでは上書きせずに
  知らせる（`--force` で `.dotfiles-bak-<日時>` に退避して置き換える）。中身と由来は `pjp mq doctor` の「ホスト別の設定」に出る
- **専用ワーカーディレクトリの事前 trust**: 初回起動時のディレクトリ信頼確認を省くため、この専用ワーカーディレクトリ 1 件のみを対象に 3 CLI へ事前 trust を追記する（Antigravity は `bootstrap-agy-settings.sh` / `agy-settings` で `trustedWorkspaces`、Codex CLI は `bootstrap-codex-config.sh` / `codex-config` で `[projects."<path>"]` `trust_level = "trusted"`、Claude Code は `bootstrap-claude-mq-trust.sh` / `claude-mq-trust` で既存通常ファイルの `.claude.json` のみへ `projects["<path>"].hasTrustDialogAccepted = true`）
- **知らせ**: `pjp mq wait` で待っている会話が読む。待っていなければ、hc の端末の会話には 1 件 1 回だけ文を送る（頭は
  `<hc from="pjp-mq">`。ターンの途中なら、終わるのをしばらく待ってから）。Orca の端末の会話には `orca terminal show`・`orca worktree ps` で
  接続・書き込み可否・チケット一致・稼働状態を確認し（ターン中・確認待ちはしばらく待ってから）、`orca terminal send --enter --wait-submit 5` で
  1 行に畳んだ文を送る（確認画面表示中で `agent_prompt_blocked` となった場合は画面を壊さず失敗とする）。送れなかったものは、次に発言が届いたときに
  hook（`pjp mark hook prompt`）が差し込む
- **常駐**: 依頼があるときだけ hc の裏の端末 `pjp-mq` で動き、することが無くなってしばらくすると終わる。hc の無いホストでは、待っている会話が
  1 手ずつ進める。常駐の `gh` は、ログインの環境の認証を使う（会話の端末だけに立てた `GH_TOKEN`・`GH_CONFIG_DIR` は渡らない）
- **承認を出せる会話**: ユーザーから答えを受けた会話だけ。子の会話（label `pjp.role=child`）からの `submit` は断る

```sh
pjp mq submit merge owner/repo 12 --head <承認した head>   # ユーザーが承認した merge を出す
pjp mq submit release owner/repo --requires 12            # ほかとまとめて 1 回で出す（単独なら --mode now）
pjp mq wait owner/repo --mine                # 知らせを待つ。終了コードの意味は pjp mq --help
pjp mq lease release owner/repo --purpose release         # 番の札を返す（済んだときも、できずに止めるときも）
pjp mq status [owner/repo] [--compact] [--all] [--json]  # キューの実行順・占有札の作業状況 (URL・CI)・待ち理由 (--compact で簡潔表示、--all で idle も展開)
pjp mq pause owner/repo                      # 止める（動かすのは resume。遮断器・ワーカー日次カウンタも解除）
pjp mq prune [owner/repo] [--terminal <住所>] [--include-asking] [--dry-run] [--json]  # 完了済み・孤児の release 専用ワーカーを安全ガード付きで片付ける
pjp mq doctor owner/repo                     # gh・hc・設定を確かめ、効いている設定・ワーカーに使える CLI・ワーカー日次起動回数を出す
pjp mq graph [owner/repo] [--date YYYY-MM-DD | --days N] [--pr N] [--format html|mermaid|ascii|json] [--out <path>] [--open]  # 意思決定ログをグラフ可視化
```

- 進み具合の正は GitHub。手元（`~/.local/state/pjp/mq/`。Windows も同じ相対パス）には、承認の追記・占有札・知らせ・したことの控え
  （`log/`。`pjp mq log`）だけを置く。人が Web で merge しても、途中で道具が落ちても、次の回が GitHub を見て続ける
<!-- dotfiles-ref.LINT.IfChange(mq-graph-cli) -->
- **構造化意思決定ログと `pjp mq graph`**: `log/YYYY-MM-DD.jsonl`（`schema = 1` 後方互換）に、状態・理由が変わったときだけ 1 件追記するエッジトリガの `decision` レコード（受付・追い越し・`update-branch` 実行/反映待ち/新 `head` 4 条件検証通過・CI 登録猶予/CI 待ち・merge・`train` 合流・`debounce`/占有札待ち・release ワーカー起動/版上げ PR 自動 merge/タグ作成/完了・`needs-fix`/`stale-approval`/`blocked`/`escalated` 返却先とメッセージ要旨・`canceled`/`expired`/`withdrawn` 破棄・手動 `pause`/`resume`/`flush`）を記録する。`pjp mq graph [<R>] [--date YYYY-MM-DD | --days N] [--pr N] [--format html|mermaid|ascii|json] [--out <path>] [--open]` で可視化でき、`<R>` 省略時は対象期間に記録のある全 repo を対象とする（既定の `html` は外部 CDN 不要の単一ファイルで `~/.local/state/pjp/mq/graphs/` へ書き出し、`--open` で OS の既定ブラウザで開く。`decision` レコード導入前の旧形式 JSONL もそのまま読み込める）
<!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/graph.rs:mq-graph-cli) -->
- 調停は既定ではマシンごと（GitHub で見える開いている版上げ PR・merge 済み・タグで噛み合う）。`[mirror] enabled = true` を設定した repo では、
  検証済みの PR ラベル経由で別マシンからの承認も直列 merge・まとめ release に合流できる
- 会話の側の手順は、agent-skills の skill `pjp-merge-pr`・`pjp-release` が持つ（打つ形は `crates/pjp-mq` の試験が見る）。使わないときは、
  端末に `PJP_MQ=off` を立てると依頼を断る（前からの手順で進める）
- 同じ失敗が 2 回続くと止まって知らせる。直したら `pjp mq resume`（`pause`・遮断器とあわせて release 専用ワーカーの日次起動カウンタも 0 にリセットする）
- 設計は dotfiles-private の ADR 183（`docs/adr/183_*`）・ADR 191（`docs/adr/191_*`）・ADR 198（`docs/adr/198_*`）

## claude-skills の Rust の道具 (shim の pjp)

claude-skills は skill の script を Rust に移している (Windows のハブでも同じ道具を動かすため。claude-skills の
`docs/superpowers/specs/2026-11-15-windows-herdr-app-hc-design.md`)。道具は `pjp <道具> …` で打つ。入口の `pjp` は公開の道具
([前の節](#ハブと子の道具-pjp-tools)) で、`hub`・`child`・`mark`・`pack`・`render`・`mq`・`agent` のほかは claude-skills の shim (`pjp-skills`) に渡す。shim は clone の
`rust-toolchain.toml` の版で `cargo build` してから道具を起こす (clone を pull すれば、次の呼び出しから新しいコードで動く)。Linux で
それを動かすための用意を、agent-skills-private の clone を持つホスト (`dotfiles.privateSkills.enable`。既定はグループ all だけ on で、
minimum のホストは使うときに足す) に 3 つ置く。

| もの | 置き場所 | 入れるもの |
| --- | --- | --- |
| rustup (cargo・rustc の proxy) | `~/.cargo/bin`・`~/.rustup` | `bootstrap-mise.sh` (手順 4) の `mise use -g rust`。言語のランタイムなので mise で入れる ([ADR 001](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/001_home_manager_migration_20260808T163454JST/README.md) の決定 6) |
| claude-skills の shim (`pjp-skills`) | `~/.cargo/bin/pjp-skills` | `bootstrap-pjp.sh` (手順 6.5.2) が使い捨ての root に `cargo install --locked --path <clone>/crates/pjp-shim` して、出来た bin を `pjp-skills` の名前で置く |
| 道具 (`pjp-<道具>`) | clone の `target/release/` | `bootstrap-pjp.sh` の `pjp-skills --build` (会話の途中で道具を初めて打ったときに、作り直しを待たせない) |

- mise の rust は、効いている間 `RUSTUP_TOOLCHAIN` を入れ、rustup はそれを repo の `rust-toolchain.toml` より上に置く。全体の rust だけでは、
  repo が固定した toolchain (claude-skills の `rust-toolchain.toml`。CI と同じ版) が mise の効いたシェルで効かなくなるので、
  `bootstrap-mise.sh` は mise の `idiomatic_version_file_enable_tools` に `rust` を足し、`rust-toolchain.toml` の channel を mise に読ませる
  (mise の文書 lang/rust の勧め)。mise が読むのは `rust-toolchain.toml` だけで、拡張子の無い古い名前の `rust-toolchain` の repo では、mise の
  効いたシェルで全体の版が勝つ (その repo に `mise.toml` で `rust` を書く)。版は go と同じく省く (入っている中の最高版。無ければ遅延を過ぎた
  最新の stable)。上げるときは `mise up rust`
- shim は `pjp-skills` の名前でだけ置き、`~/.cargo/bin/pjp` は置かない (`~/.cargo/bin` は PATH で Nix の profile より前にあり、公開の入口 `pjp` を
  覆うため。dotfiles-private の ADR 124)。clone の shim の crate の bin の形 (前の `pjp` だけ・`pjp` と `pjp-skills`・`pjp-skills` だけ) によらず、
  出来た bin (`pjp-skills` があればそれ、無ければ `pjp`) を `pjp-skills` の名前で置く (shim は argv[0] を読まない)
- 前の手順が `cargo install` で入れた `~/.cargo/bin/pjp` (cargo の記録 `~/.cargo/.crates.toml` に `pjp-shim` の bin `pjp` がある) は、
  `cargo uninstall --root ${CARGO_HOME:-~/.cargo} pjp-shim` で外す。外すのは、PATH にほかの `pjp` (公開の入口。home-manager の pjp-tools) があり、
  新しい shim を作れてから (作った bin を `pjp-skills.new` に写し、外してから `pjp-skills` に置く)。公開の `pjp` が PATH に無い (switch の前に
  この script だけを流したなど) ときと、作るのが落ちたときは、外さずに警告する (外すと `pjp` や private な道具が無くなる)。記録に `pjp-skills` も
  ある前の形は、外すと一緒に消えるので、版が同じでも作り直す。記録に無い `~/.cargo/bin/pjp` (ほかのもの) は外さずに警告する
- shim は、無い・起きない・版 (`pjp-skills --version`。shim は bin の名前によらず `pjp <版>` と出す) が clone の `crates/pjp-shim` の版と違う
  ときだけ入れ直す (shim は動きを変えたら版を上げる決まり)。cargo は clone の中で、clone の `rust-toolchain.toml` の channel を
  `RUSTUP_TOOLCHAIN` にして打つ (shim と同じ。mise の `RUSTUP_TOOLCHAIN` や cwd に引きずられない)。入れ先は使い捨ての `--root` (`~/.cargo` に
  `pjp` も cargo の記録も残さない) で、使い捨ての `--target-dir` で毎回作り直して link する (`cargo install --path` は既定で workspace の
  `target/` を使い、前に作った exe を link し直さずに写すことがあるため)。置いた後に shim が起きなければ警告して止まる。
  `pjp-skills --build` は毎回流す (clone が変わっていなければ cargo の確かめだけで終わる)
- リンカの `cc` の無い Linux (example-wsl など) と cargo の無いマシンでは、claude-skills の nix の devShell (`path:<clone>/nix`。rustup と cc がある)
  の中で `cargo install`・`cargo uninstall` を打つ。devShell の cc で作った exe は devShell の glibc に結ばれるので、devShell を
  `~/.local/state/dotfiles/pjp-shim-devshell` の profile に残す (nix の GC root)。入れられたら、その profile の前の世代は消す。道具の方は
  shim が同じ判断をする (GC root は clone の `target/pjp-devshell`)
- `~/.cargo/bin` は login のシェルの PATH にも入れる (`home/modules/shell-common.nix` の `home.sessionPath`)。対話の bash は `~/.cargo/env`
  でも足すが、hc の core が読む login の環境には入らなかった ([後述](#hc-の-core-の-env-と-hc-の子の-path))
- どこで落ちても止めない (警告して続ける)。shim が無くても、claude-skills の skill は今までどおり `scripts/` の bash・Python で動く
- Windows の側 (skill の配置・shim の `pjp-skills`・`pjp-skills --build`・公開の道具 (手順 pjp-tools)・notion.json・Claude Code の settings.json の env・hc と herdr-app の skill・ハブ) は、
  Windows の runner の手順 ([`win/README.md`「claude-skills と Windows のハブ (W0-2)」](../win/README.md#claude-skills-と-windows-のハブ-w0-2))

```sh
~/dotfiles/setup --steps bootstrap-pjp     # shim を (要れば) pjp-skills として入れ、前の ~/.cargo/bin/pjp を外し、道具を作る
./nix/scripts/bootstrap-pjp.sh --dry-run   # 打つコマンドだけを見る
pjp-skills --version                       # 入れた shim の版
pjp --version                              # 公開の入口の版と、見つけた pjp-skills の場所
pjp doctor                                 # shim・clone・toolchain・外の道具 (git・gh・ntn・hc) を 1 行ずつ確かめる
```

## herdr-core (hc) を Nix で入れる

herdr-app (herdr の desktop app) は、SSH でつないだ machine (server) の terminal を、その machine の herdr-core に持たせる。手元の core は
SSH で remote の `herdr-core connect` を起動し、remote は非対話の sh で `p=$(command -v herdr-core) || p=$HOME/.local/bin/herdr-core` を探す
(herdr-core の `crates/herdr-core/src/machines.rs`)。server になりうる Linux のホストに herdr-core を入れるため、`home/modules/herdr-core.nix` が
既定で Linux の全ホストに入れる (`dotfiles.herdrCore.enable`。入れないホストは、そのホストの modules で false にする。macOS には入れない)。
Windows は `win/herdr-app/Install-HerdrApp.ps1` が入れる ([`win/README.md`](../win/README.md#herdr-app))。

- 公式の Linux 版 (`https://releases.herdr.dev/core/<版>/herdr-core-linux-<arch>.tar.gz`。static-pie の単体の binary) を、
  `pkgs/herdr-core/releases.json` の版と sha256 で落とす (`pkgs/herdr-core/`)。nixpkgs の herdr-core は、dotfiles の nixpkgs の固定にまだ無く、
  版も Windows とずれるので使わない
- 版は Windows の herdr-core と同じ (同じ `releases.json`。Windows へは manifest の `base = "nix"` で `herdr-releases.json` として配る)。
  同じ版なら、Windows の herdr-app・hc が machine としてつなぐときに、写し直しを聞かれない
- `herdr-core` と `hc` を home.packages に入れ、`~/.local/bin/herdr-core`・`~/.local/bin/hc` も同じ binary へのリンクにする
  ([下](#非対話の-ssh-から見つかるか))。前に `hc machine add --install` などで写したものは、リンクに置き換わる (force。home-manager は
  中身が同じふつうのファイルを置き換えないので、リンクを張る前に activation が消す)。古い写しが残ると、PATH で `~/.local/bin` が nix の
  profile より先に来て (`home.sessionPath`)、対話の `hc` が古い版になる。同じ版の写しでも、store の外の書けるファイルのままだと、そこから
  打つ `hc update` が nix のものとして断られず、公式の最新へ上がる (Linux には取得元のフィードが無い)
- package の `bin/herdr-core` (と、それへの symlink の `bin/hc`) は、core を立てたシェルに固有の env を外してから本物
  (`libexec/herdr-core/herdr-core`) を起こす包み ([下](#hc-の-core-の-env-と-hc-の子の-path))。外すのは旧 herdr (TUI) の pane の印
  (`HERDR_ENV`・`HERDR_PANE_ID`・`HERDR_TAB_ID`・`HERDR_WORKSPACE_ID`・`HERDR_SOCKET_PATH`・`HERDR_BIN_PATH`・`HERDR_SESSION`・
  `HERDR_STARTUP_CWD`) と、mise の全体の rust が対話のシェルに入れる `RUSTUP_TOOLCHAIN`。hc が読む `HERDR_RELEASES_URL` などは外さない
  (名前で外す)。本物の実体は store の中のままなので、`hc update` が断るのも、`hc machine add --install` が写すもの (本物の exe) も変わらない
- switch せずに試すなら:

  ```sh
  nix run ./nix#herdr-core -- --version   # hc <固定した版>
  ```

### hc の core の env と hc の子の PATH

hc の core は、立ったときの env で動き (Linux では systemd の user の transient unit `hc-serve-*`・`hc-hold-*`)、hc の子
(端末と `hc exec` のコマンド) をその env で起こす。hc 0.1.23 から、止まった core を暗黙に起こすとき (`hc ls`・`hc run`・`herdr-core connect`
など) は、呼んだ process の env を捨て、HOME・SHELL・`HC_SESSION` などの決まった名前だけを種に、アカウントの shell の非対話の login 環境を
読んで使う。明示の起動 (`hc server start`・`hc server restart --fresh`) は、打ったシェルの env を写す (0.1.22 までは、どの起動も呼んだ
process の env を写し、SSH で立った Linux の core だけが login 環境を 1 回読んでいた。`hc --skill` の「Status, recovery, and cleanup」)。`--via` の machine は、`--via` のコマンドが login のシェルなら同じになる (Windows の hc が
`wsl.exe -d example-wsl --cd ~ -e bash -lc` でつなぐ example-wsl の形)。hc の手引きの例の `--via 'wsl.exe -d <distro> -e sh -c'` で足した machine は login の
環境を読まないので、`bash -lc` で足し直す。

- login の環境の PATH (`home/modules/shell-common.nix`。`~/.profile` が読む hm-session-vars と、fish の config.fish が読む同じ中身) に、
  `~/.cargo/bin` (agent-skills-private の shim の `pjp-skills`。`privateSkills.enable` のホスト) を前に、mise の shim (`~/.local/share/mise/shims`。mise で入れる
  `agy`・`node` など。`herdrCore.enable` のホスト) を最後に足す。`mise activate` は対話のシェルでだけ効くので、前は hc の子から mise の道具 (claude を
  mise で入れていたころの `claude` も。今の claude は home-manager の profile にある) を名前で引けなかった。shim を最後に置くのは、project で mise に入れた道具の shim が Nix の同じ名前の道具を隠さないため (mise の shim は、
  cwd に版の無い道具だと「No version is set for shim」で落ちる)。対話のシェルでは `mise activate` が install の場所を前に足すので、
  今までどおり mise の版が先に来る
- 旧 herdr の pane で打った最初の hc (WSL を立ち上げ直した後の `hc ls`・pane の中の `hc server restart --fresh`) から core が立つと、
  pane の `HERDR_*` が hc の子に漏れ、旧 herdr を相手にする道具 (前の hook の `ssh-agent-notice.sh`・`op-reason-guard.sh`、claude-skills の
  `ticket.sh`) が古い herdr を呼んでいた。対話のシェルから立つと、mise の全体の rust の `RUSTUP_TOOLCHAIN` も子に付き、子が claude-skills の
  worktree で打つ cargo が `rust-toolchain.toml` の版 (CI と同じ版) でなく全体の版になる。package の包みが hc の入口でどちらも外すので、
  どこから core が立っても漏れない。旧 herdr はやめたが、`HERDR_*` は前に旧 herdr の pane から立てた core が残る間の守りとして外し続ける
  (`pjp child new` も、子に渡す env から同じ名前を外す。[旧 herdr をやめた](#旧-herdr-をやめた))。hook は `HERDR_ENV` を見ず、子は hc の
  端末で見分ける ([前述](#1password-の-ssh-承認を知らせるフック))
- 包みが外すのは上の名前だけ。対話のシェルや Claude Code の会話から core を立てると、ほかの固有の値 (mise の go の `GOROOT`・会話の
  `CLAUDECODE` など) は子に付くので、core は login の環境で立てる・立て直す (下)。名前付きのアカウントの会話から立てれば、アカウントの印
  (`CLAUDE_CONFIG_DIR`・token) も付く。`pjp child new` の子と `pjp mq` の release 専用ワーカーの claude は、これを外して起こすので影響を受けない
- `dotfiles.agents.gitViaGh.enable` のホストでは、包みが GitHub を gh の資格情報 (HTTPS) で通す組 (`lib/git-via-gh.nix` の insteadOf の 2 つと
  gh の credential helper) を `GIT_CONFIG_KEY_<n>` / `GIT_CONFIG_VALUE_<n>` で core の env に足す (`pkgs/herdr-core/default.nix` の「GitHub を
  gh の資格情報 (HTTPS) で通す組」)。Claude の会話の env (settings.json) の組は `hc exec`・`hc run` の子に付かないので、ハブが
  `hc exec --on <machine>` で打つ素の `git fetch` が、remote が `git@github.com:` のままの repo で SSH に出て 1Password の確認の窓を出していた
  - 入口の包みで足すので、明示の起動の core と、0.1.22 までの core (SSH 先の `herdr-core connect`・手元の WSL の `wsl.exe … bash -lc`・
    対話のシェルの最初の hc から立ったもの) に入る。login の環境の全体 (hm-session-vars) には書かない (core の外の login のシェル・cron・
    ほかの道具の git は今までどおり)
  - 0.1.23 からの暗黙の起動は、包みの足した env を種に入れないので、包みだけでは組が落ちる。`home/modules/herdr-core.nix` が、~/.profile
    (bash・sh の login) と config.fish の login の初期化に、hc の取り込みの shell (`HC_LOGIN_CAPTURE` がある) のときだけ package の
    `libexec/herdr-core/login-git-config` で同じ組を足す行を置く (`pkgs/herdr-core/default.nix` の「hc が login の環境を取り込むときの組」)。
    ほかの login のシェルには足さない。`HC_LOGIN_CAPTURE` は hc の内部の名前なので、checks の `herdr-core-git-via-gh-test` が本物の
    binary にその名前があるかを見る (版を上げる PR の CI で落ちる。落ちたら hc の取り込みの形を読み直し、足し方を合わせる)
  - core が立てる端末 (herdr-app でユーザーが開く shell・子の Claude) にも引き継がれる。ユーザーが herdr-app の端末で打つ素の
    `git push` も gh の HTTPS で GitHub へ出る (GitHub 以外の remote と ssh のホスト別名は今までどおり ssh)。署名の設定は入れないので、
    commit の署名は変わらない
  - 前から `GIT_CONFIG_COUNT` があれば後ろへ連番で足し、同じ組は重ねない。Claude Code は settings.json の env の `GIT_CONFIG_COUNT` と
    `GIT_CONFIG_KEY_0`… を受け継いだ env の上に置くので、Claude の会話の中では settings.json の組 (無署名と、gitViaGh なら同じ gh の組) が
    効く (core の組の index は settings.json のもので上書きされるか、`GIT_CONFIG_COUNT` の外になる)。`pjp child new` が agy・codex の子に
    渡す組も `GIT_CONFIG_COUNT` を 0 から書くので、同じく子の側が効く
  - false のホストの包みは組を足さない (前と同じ package)。効くのは core が次に立った時から (下の「立て直す」)
- 素の claude を token で起こすホスト (`dotfiles.claude.tokens.default`) では、wrapper の dir (`~/.local/share/claude-account/bin`) を login の
  環境の PATH の頭に足す ([前述](#素の-claude-を-token-で起こす-default))。宣言して初めて switch したら、下のとおり core を立て直す
- 立っている core の env は、立て直すまで変わらない。setup で login の PATH が変わったら、login の環境で core を立て直す。WSL (example-wsl) の core は
  Windows の PowerShell から (`--fresh` は、そのシェルの env を新しい端末に使う):

  ```powershell
  wsl.exe -d example-wsl --cd '~' -e bash -lc 'hc server restart --fresh'
  ```

  SSH 先の Linux は、herdr-app の外の素の SSH のログインで `hc server restart --fresh` (hc の文書の勧め)。立っている端末 (会話) は残り、
  新しい env は次に立てる端末から効く

### hc の skill (~/.claude/skills/hc)

herdr-core のパッケージは agent skill を同梱せず、`hc --skill` が hc の CLI の手引き (Markdown。hc の版ごとに中身が変わる) を出す。
`home/modules/claude.nix` が、home.packages の hc と同じ package の `hc --skill` に frontmatter (name `hc` と、使う場面の description) を
足した `SKILL.md` を Nix の build で作り (`pkgs/herdr-core/claude-skill.nix`)、`~/.claude/skills/hc` に張る (`herdrCore.enable` のホスト)。

- frontmatter と、作った版を書くコメントは `pkgs/herdr-core/claude-skill-head.md`。Windows は runner の `hc-skill` の手順が同じ head で
  `%USERPROFILE%\.claude\skills\hc\SKILL.md` を作る ([`win/README.md`「claude-skills と Windows のハブ (W0-2)」](../win/README.md#claude-skills-と-windows-のハブ-w0-2))
- hc の版を上げる (`pkgs/herdr-core/releases.json`) と derivation が変わり、次の switch で作り直る (setup の手順は要らない)
- 確かめるのは flake の checks の `claude-hc-skill` (name が `hc`・本文が `hc --skill` の出力そのもの)

### 非対話の SSH から見つかるか

remote の探し先の 1 つ目 (`command -v herdr-core`) は、非対話の SSH の PATH に nix の profile が入るかで決まる。

- multi-user の Nix の Ubuntu (今の WSL の PC など): installer が `/etc/bash.bashrc` の先頭に `nix-daemon.sh` を読む行を足し、Ubuntu の bash は
  SSH から起こされると (`SSH_CLIENT` がある) それを読むので、`~/.nix-profile/bin` が PATH に入る (2026-11-10 に、sshd が渡す環境を真似た
  `bash -c` で確かめた)
- single-user の Nix は `~/.profile` にしか足さず、home-manager の `~/.bashrc` は先頭で非対話を返すので、入らない

どちらでも見つかるよう、2 つ目の `~/.local/bin/herdr-core` もリンクにしている (実体は store の binary)。

### ログアウトしても止めない (linger)

herdr-core の server は、user の service (`hc-serve-<id>.service`) として user manager (`user@<uid>.service`) の中で動く。systemd の linger が
無いと、最後の login session が消えてから logind の `UserStopDelaySec` (既定 10 秒) で user manager ごと止まり、server と agent も止まる。
Windows の herdr-app は、linger の無い Linux のホストを machine add すると「Agents on <ホスト> stop when you disconnect」と警告する。
そこで、herdr-core を入れるホストでは linger も既定で有効にする (`dotfiles.linger.enable`。既定は `dotfiles.herdrCore.enable` と同じで、
herdr-core を足した Linux か、グループ all の Linux なら true。グループからは on にならず、herdr-core に付いてくる。dotfiles-private の ADR 109・[ADR 101](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/101_linger_with_herdr_core_20261125T152150JST/README.md))。
有効にすると、user manager と user の service はマシンの起動の時から動く (ログインを待たない)。cc-pages・T3 Code
なども、同じわけでログアウトしても止まらなくなる。

有効にするのは setup の手順 `linger` (3.5。switch の直後・bootstrap の前。「既存マシン更新」にも入る)。値は switch が置く
`~/.local/state/dotfiles/group.json` の `tools.linger` から読む。

| ホスト | 手順 `linger` がすること |
| --- | --- |
| option が true で Linger が yes でない | `sudo loginctl enable-linger <ユーザー>` を打つ (sudo を呼ぶのはこのときだけ) |
| Linger が yes | 何もしない (sudo を呼ばない) |
| option が false | 飛ばす (結果に `↷ … (このホストでは off)`)。有効にした linger は外さない (外すなら `sudo loginctl disable-linger <ユーザー>` を手で打つ) |
| NixOS (`/etc/NIXOS` がある) | loginctl を打たない。nixos-config に `users.users.<名前>.linger = true;` を書いて `nixos-rebuild switch` する (NixOS では linger は system の設定が正で、手で打った linger を activation が戻しうる) |
| systemd が動いていない (systemd の無い WSL・macOS)・`loginctl` が無い | 何もしない |
| この手順を持つ世代へまだ switch していない (`tools.linger` が無い) | 何もしない |

- sudo がパスワードを訊けない (パスワード無しで通らず、端末も無い。Claude の Bash tool から打ったときなど) ときと、`enable-linger` が
  落ちたときは、手順を止めずに飛ばす (落ちたときは警告のまとめにも出す)。最後の「残りの手作業」が「systemd の linger が有効でない
  (Linger=no)」と直し方 (`--steps linger`・NixOS は nixos-config) を出す。手順を選ばなかった回 (「新しいマシン適用」・`--steps`) も同じ
- 手順は bootstrap の前に走るので、`bootstrap-t3-code.sh` が同じ実行の中で linger を確かめるときには揃っている
- WSL でも既定で有効にする。WSL の distro は、wsl.exe から入った会話の process が無くなると止まり、user manager はそれに数えないので、
  linger で distro が止まらなくなることは無い
- 要らないホストと、sudo を使えないホスト (sudoers に居ないユーザー。訊かれたパスワードが通らず、`--update` のたびに落ちる) は、そのホストの
  modules (dotfiles-private に登録したファイルか、ローカル flake の tmp) で false にする (警告と「残りの手作業」もそう案内する):

  ```nix
  modules = [ { dotfiles.linger.enable = false; } ];
  ```

```sh
loginctl show-user "$USER" --property=Linger   # Linger=yes なら有効
~/dotfiles/setup --steps linger                 # この手順だけ流す (中で sudo を呼ぶ)
```

### hc update と hc machine update を打たない

- store の core は、`hc update` が「nix のもの」として断る (`… belongs to nix`・`update it in your Nix configuration`)。実行ファイルの実体
  (`~/.local/bin` のリンクもたどる) が `/nix/store/` の下にあるため (herdr-core の `crates/herdr-core/src/client.rs` の `manager_of`)
- dotfiles が入れたホストへ、ほかの machine から `hc machine update` (と herdr-app の machine の更新) を打たない。`~/.local/bin/herdr-core` を
  落とした binary に置き換える (次の switch が、同じ版でもリンクに戻す)
- 版は `pkgs/herdr-core/releases.json` を上げる PR で、Windows と一緒に上げる ([`win/README.md`](../win/README.md#固定した版を上げる))。merge の後に
  Linux は各マシンで `~/dotfiles/setup --update` (home-manager の switch)、Windows は `dotfiles --self-update apply` (runner の手順 `herdr-app`) で揃える。上げた版と古い版の machine が
  混ざると、つなぐときに写し直しを聞かれる (too old to talk to) ので、続けて上げる

### dotfiles を当てないホスト

dotfiles の home-manager を当てない Linux のホストへは、Windows の herdr-app・hc が machine を足すときに入れる (`~/.local/bin/herdr-core`)。
Windows のフィード (`HERDR_RELEASES_URL`) の core の manifest には Linux (x86_64・aarch64) の target も載せているので、同じ版のその target の
build を公式から落とし、固定した sha256 で確かめる (Linux の hc が同じフィードを読んで、sha256 が合わなければ断ることを確かめた)。
Linux の hc から別の CPU の Linux (x86_64 と aarch64) へ入れるときは、Linux に取得元のフィードが無いので、公式の版つきの manifest の sha256 を
使う (版は同じでも、dotfiles が固定した値は通らない)。macOS へは入れない (フィードに macOS の target を載せていない)。

### 成果物を落とせないとき

Linux の switch は、herdr-core の成果物を releases.herdr.dev から落とす (cache.nixos.org には無い)。その store path を持っていないホストでは、
落とせない・sha256 が合わない (公開の後で差し替えられた) と switch が丸ごと落ちる。急いで setup を通すなら、そのホストで
`dotfiles.herdrCore.enable = false` にする (表は[前述](#足したホストに書く値)。差し替えの扱いは
[`win/README.md`「固定した版の成果物が変わったとき」](../win/README.md#固定した版の成果物が変わったとき))。

## herdr-app (Linux) を Nix で入れる

herdr-app (herdr の desktop app) の公式の Linux 版を、Windows の herdr-app と同じ版で入れる (`dotfiles.herdrApp.enable`。既定は all の Linux で
`herdrCore.enable` も on のとき。minimum のホストは、そのホストの modules で `true` にする)。窓の terminal は手元の herdr-core が持つので、
`herdrCore.enable` の無いホストでは効かない (core が無いと app は公式の install.sh で `~/.local/bin` に入れようとする)。Windows は
`win/herdr-app/Install-HerdrApp.ps1` が入れる ([`win/README.md`](../win/README.md#herdr-app))。

- 公式の Linux 版 (`https://releases.herdr.dev/app/<版>/herdr-app-linux-<arch>.tar.gz`) を、`pkgs/herdr-core/releases.json` の app の版と
  sha256 で落とす (`pkgs/herdr-app/`)。版は Windows の app と同じで、上げ方も同じ PR ([`win/README.md`「固定した版を上げる」](../win/README.md#固定した版を上げる))
- 配布物は動的リンクの単体の binary (interpreter は `/lib64/ld-linux-x86-64.so.2`)。`autoPatchelfHook` で interpreter と NEEDED (libxcb・
  libxkbcommon・libgcc_s) を store のものにし、窓を描くときに dlopen で読む libvulkan・libEGL・libwayland・libxkbcommon-x11 は RUNPATH に足す。
  `LD_LIBRARY_PATH` にしないのは、app が立てる core と、その terminal の子にまで写るため
- GPU の driver (Vulkan の ICD・EGL の vendor) は、nixpkgs の vulkan-loader と libglvnd が NixOS の `/run/opengl-driver` から読む
  (`hardware.graphics.enable` の NixOS の desktop)。NixOS でない Linux では driver を読めないので、nixGL などで包む (dotfiles では扱っていない)
- `bin/herdr-app` は、環境変数 `HERDR_RELEASES_URL` を package の中のフィード (`share/herdr-app/releases`。`app/latest.json`・`core/latest.json`・
  `core/<版>/manifest.json`) の `file://` にして本物 (`libexec/herdr-app/herdr-app`) を起こす包み。フィードには固定した版だけを載せる
  (Windows のフィードと同じ形。app は Linux の 2 つの target、core は 3 つの target)。app は今の版にしか上がらず、Settings の Updates は
  「Up to date」になる。store の binary は書き換えられないので、版は releases.json を上げて switch で上げる
- アプリの一覧には `Herdr` (`herdr-app.desktop`) とアイコン (`hicolor/scalable/apps/herdr-app.svg`) が出る (home.packages の profile の `share`)
- app の設定は `~/.config/herdr-app`。dotfiles のキーと自作の mod は、ホストのファイルで明示したときだけ配る ([次節](#herdr-app-linux-のキーと-mod))
- switch せずに試すなら `nix run ./nix#herdr-app` (NixOS の desktop で窓が開く)。build の試験 (`nix build ./nix#checks.x86_64-linux.herdr-app-test`)
  は `herdr-app --version`・RUNPATH・フィード・包みを見る (窓は開かない)。home の評価は `checks.<system>.herdr-app-state`

### herdr-app (Linux) のキーと mod

Windows の herdr-app と同じ dotfiles のキー (prefix の `Ctrl+K`・space とタブの移動など) と自作の mod (prefix の小窓・worktree を消す小窓・ConvTree・
MQ サイドバー・要判断トレイ・履歴ナビゲーション・サイドパネルのタブ・ハブの panel)、ハブの印 (pjp-spaces) を、Linux の herdr-app の home (`HERDR_APP_HOME` → `$XDG_CONFIG_HOME/herdr-app` →
`~/.config/herdr-app`) に配る。配るのは、ホストのファイルで明示したホストだけ (どちらの switch もグループでは on にならない)。herdr-app を手で
使う desktop のマシンで書き、ヘッドレスのサーバーには書かない。

| switch (`modules`) | 配るもの | Windows の対 |
| --- | --- | --- |
| `dotfiles.herdrApp.mods.enable` | `win/herdr-app/mods/` の自作の mod (pjp-prefix・pjp-worktree-remove・pjp-convo-tree・pjp-mq-sidebar・pjp-attention-tray・pjp-nav-history・pjp-sidebar-tabs・pjp-hub-panel) と、`win/herdr-app/keys.json` のキーの `keys.json` への書き足し。GNOME のワークスペースの左右の移動を `Ctrl+Super+←→` に替える (下の GNOME の件) | `windowsHerdr` の手順 `herdr-app-mods`・`herdr-app-keys` |
| `dotfiles.herdrApp.hub.enable` | ハブの mod pjp-spaces と、同梱の layout main を写した layout pjp-main (sidebar の Spaces を pjp-spaces にし、ConvTree・MQ・Spaces・Agents をタブで切り替え、下部に要判断トレイ `sidebar-attention`、work 末尾に履歴ナビゲーション `nav-history` を置く)。`mods.enable` も付いてくる | `herdrHub` の手順 `herdr-app-pjp-spaces` |

```nix
# ホストのファイル (dotfiles-private の nix/hosts/<ホスト>.nix) の modules
dotfiles.herdrApp = {
  enable = true; # herdr-app を入れる (herdrCore.enable も要る)
  hub.enable = true; # ハブを持つ desktop。mods.enable も付いてくる
};
```

- 配るのは setup の手順 `bootstrap-herdr-app` (`nix/scripts/bootstrap-herdr-app.sh`。`# tool: herdrApp`)。home-manager は switch の値を
  `~/.local/state/dotfiles/herdr-app.json` に置くだけで、`~/.config/herdr-app` を Nix の store のファイルにしない (mod のフォルダには app が
  `gpui-kit.d.ts`・`jsconfig.json` を書き、`keys.json` と `layouts/` は app も書き換える。mod の `image()` は home の外を読めないので、store を
  指す link にもしない)。`mods.enable`・`hub.enable` を herdr-app を入れないホスト (`herdrApp.enable` か `herdrCore.enable` が false) で書くと、
  評価で止める
- 中身と決まりは Windows と同じ ([`win/README.md`](../win/README.md#herdr-app-の-mod) の「herdr-app の mod」「herdr-app のキー」「herdr-app の印
  (pjp-spaces)」): mod は記録つきのコピー (このマシンで直したファイルは警告して残す。repo から消えたファイルは、中身が記録どおりなら消す)、
  キーは `keys.json` への書き足し (ほかのキーと順は残す。書く前の中身を `~/.local/state/dotfiles/herdr-app-keys/backup/` に写す)、layout
  pjp-main は初めて作るときに `herdr-app do layout.clone` で main を写す (開いている窓の表示が pjp-main に替わる)。記録は
  `~/.local/state/dotfiles/` の `herdr-app-mods.deployed.json`・`herdr-app-pjp-spaces.deployed.json`・`herdr-app-keys.applied.json` (Windows の
  runner と同じ名前と形)。win-runner の CI (Linux) が、Windows の runner の 3 手順とこの script を同じ中身で流して突き合わせる (`matches_bash`)
- herdr-app を一度起こしてから流す (`keys.json` と同梱の `layouts/main.json` は app が初めて起きたときに書く。無ければ警告して、その分は
  書かない)。layout pjp-main を初めて作るのは、herdr-app の窓が開いていて表示が main のときだけ (ほかの layout を表示していれば作らない)
- 衝突 (このマシンで直した mod のファイル・キー・pjp-main) を dotfiles の中身で上書きするなら、手で
  `~/dotfiles/nix/scripts/bootstrap-herdr-app.sh --force` を打つ (`--dry-run` は、書かずにすることを出す)。setup は `--force` を付けない
- switch を false に戻しても、前に配ったものは消さない。外すなら Windows の「herdr-app の印 (pjp-spaces)」の切り戻しと同じく、表示を main に
  戻してから `~/.config/herdr-app` の `layouts/pjp-main.json` と `mods/` の dotfiles の mod を消し、`keys.json` のキーは手で外す
- ハブの panel (mod pjp-hub-panel) は Linux のハブでも使う。ハブの道具 (`pjp hub panel open`・`pjp hub hello` の panel の行・hook の知らせ) は、
  Linux では pwsh を要らない (Windows のハブだけが pwsh 7.3 以降を要る)。メモの `/` で始まるパスは、mod が `xdg-open` (無ければ `open`) で
  開く。ハブの会話の手は skill `pjp-hc-hub` の `references/panel.md` (道具は Windows と同じ字面で、パスは `/` で書く)
- **GNOME は `Ctrl+Alt+←→` を取る。** GNOME の既定 (`org.gnome.desktop.wm.keybindings` の `switch-to-workspace-left`・`-right`) は
  `Ctrl+Alt+←→` でワークスペースを左右へ移り、そのままでは layout pjp-main の `Ctrl+Alt+←→` (サイドパネルのタブを左右へ送る) が herdr-app に
  届かない。そこで `dotfiles.herdrApp.mods.enable` のホストでは、home-manager の `dconf.settings` でワークスペースの左右の移動を
  `Ctrl+Super+←→` (Windows の仮想デスクトップの `Ctrl+Win+←→` と同じ手) に替え、`Ctrl+Alt+←→` を herdr-app に渡す。ほかの既定のキー
  (`Super+PageUp/Down`・`Super+Alt+←→` など) は残す。dconf のキーは並び全体で書くので、GNOME 50.4 の既定の並びのうち `Ctrl+Alt+←→` だけを
  替えて書いている (GNOME が後で既定の並びを変えても追わない。値は `nix/home/modules/herdr-app.nix`)。GNOME 50.4 の既定では `Ctrl+Super+←→` は
  どこにも当たっていない (`Super+Ctrl` は 1〜9 だけ)。効くのは `~/dotfiles/setup --update` の後で、mods.enable を外すと home-manager が値を消して
  GNOME の既定に戻す。`Ctrl+Alt+↑↓` (space の移動) は GNOME の既定が空なので元から届く。ほかの dotfiles のキー (`Ctrl+K`・`Ctrl+Q`・`Ctrl+↑↓`・
  `Ctrl+PageUp/Down`・`Alt+↑↓`) も GNOME の既定とは重ならない (2026-12-21 に GNOME 50.4 の `gsettings` で確かめた)

## CI

`.github/workflows/nix.yml` が、main への push と PR で走る（`nix/**`・`win/**`・workflow 自身が変わったときだけ）。
通常 PR では軽量ゲート（`lint`・`win-ps-tests`・`lock-age`・`head-diff`）だけを並列実行し、重いチェック
（`eval-all-systems`・`check` 4 シャード・`closure-scan`）は `push` (main) の事後チェックと `workflow_dispatch` で実行する
（PR でも PR 作成時に `ci:full` ラベルを付与するかラベル付与後に push した PR、または `nix/flake.lock` を変更する PR はフル実行する。ラベル付与のみでは再起動しない）。
また `push` (main) で直前親 commit との差分が版上げ 3 ファイル（`VERSION`・`nix/lib/version.nix`・`CHANGELOG.md`）のみ、かつ
直前親で重い 6 CheckRun（`eval-all-systems`・`check` 4 シャード・`closure-scan`）がすべて成功済みのときは重いチェックを省略する（`lint` の整合チェック等は毎回実行）。
毎朝 6:00 (JST) の定期実行では `closure-scan` だけが回る。Actions の画面から手で流すこともできる
（`workflow_dispatch`。lock-age の下限日数を下げる `min_release_age_days` は[前述](#依存-flakelock-の更新)）。

| ジョブ | 表示名 | ランナー | いつ | 内容 |
| --- | --- | --- | --- | --- |
| `plan` | CI 実行計画 | ubuntu-latest | push / PR / 手動 | `.github/scripts/nix-ci-plan.sh` で重いチェック (`eval-all-systems`・`check` 4 シャード・`closure-scan`) の実行要否 (`run_heavy`) を判定する（迷ったとき・API 失敗時は安全側で `true`） |
| `eval-all-systems` | flake check (eval all-systems) | ubuntu-latest | push (main) / 手動 / PR (`ci:full` または `flake.lock` 変更) | 全 system の評価のみ（`nix flake check --all-systems --no-build ./nix`）。`check` と並列に走る |
| `check` | flake check (x86_64-linux / `<shard>`) | ubuntu-latest × 4 | push (main) / 手動 / PR (`ci:full` または `flake.lock` 変更) | `.github/scripts/nix-check-shard.sh` で `checks.x86_64-linux` の全属性を動的取得し、`home-state`・`pkgs`・`scripts-1`・`scripts-2` の 4 シャードへ排他・網羅分割して Magic Nix Cache v15（GitHub Actions Cache）と共に並列ビルドする（[後述](#テスト)）。`home-state` シャードでは続けて sandbox への activate と冪等性・`warnings` が空か（nixpkgs の例外の消し時の警告は落とさず annotation。[前述](#猶予の日数と例外-release-agenix)）も確かめる |
| `lock-age` | flake.lock の遅延ポリシー | ubuntu-latest | push / PR / 手動 | 本体の `flake.lock` の pin が下限日数を満たすか（図の skill の flake は agent-skills へ移し、そちらの CI が見る。`flake-lock-age.sh check`。日数と例外は `release-age.nix`。[前述](#依存-flakelock-の更新)） |
| `lint` | lint | ubuntu-latest | push / PR / 手動 | `nixfmt --check` / `shfmt -d` / `shellcheck` → テストの先頭に「## 確かめること」があるか（`check-test-headers.sh`。[後述](#テスト)）→ テストの判定で `grep -q` をパイプの先に置いていないか（`check-test-grep-q.sh`。[後述](#テスト)）→ Claude Code の skill・agent・command の frontmatter（`check-claude-frontmatter.sh`。[前述](#frontmatter-を確かめる)）→ 公開の skill の文書が写さないディレクトリを相対パスで指していないか（`check-skill-dir-refs.sh`。`nix/files/claude/skills/README.md` の「skill の追加」）→ skill が太り直していないか・名前で指した見出しが切れていないか（`check-skill-docs.sh`。同じ README の「太らせない」）→ `docs/` を置かない検証 → `nix/scripts/*.sh` の実行 mode → `win/runner/groups.json` の鮮度 → git が追う `rust-toolchain.toml` の `channel` がどれも同じか → `VERSION` / `nix/lib/version.nix` / `CHANGELOG.md` 整合 → CI / Release スクリプトのテスト（`nix/tests/nix-ci-plan.test.sh`・`nix-check-shard.test.sh`・`release-publish.test.sh`・`semver-release.test.sh`・`dist-ready.test.sh`） |
| `win-ps-tests` | PowerShell のテスト (win/) | ubuntu-latest | push / PR / 手動 | `win/` の PowerShell のテスト (`win/*/*.Tests.ps1`。nixpkgs の pwsh・openssh・ghq・fzf・python3 で `lint` と並列に流す。[`win/README.md`](../win/README.md#powershell-のテスト)) |
| `closure-scan` | 閉包の脆弱性スキャン | ubuntu-latest | push (main) / 手動 / 毎朝 / PR (`ci:full` または `flake.lock` 変更) | Magic Nix Cache v15 で閉包と sbomnix のビルドキャッシュを共有しつつ、閉包を SBOM にして OSV / GHSA / NVD と照合し、whitelist に無い findings があれば落ちる（`closure-scan.sh scan`。findings の表（`report.txt`）を summary に出す。sbomnix を前の pin から組めるよう履歴を全部取り、どの pin から取ったかも summary に出す。[前述](#閉包のスキャンと-pin先端の差分-遅延の補完)） |
| `head-diff` | pin と先端の閉包差分 | ubuntu-latest | PR | `nix/flake.lock` が動いた PR だけ、pin と先端で閉包を組んで版の差を summary に出す（`closure-head-diff.sh`）。差があっても落とさない |

`aarch64-linux` と `aarch64-darwin` は CI でビルドせず**評価のみ**（`--all-systems --no-build`）。
オプション名の誤りやプラットフォーム分岐の壊れはこれで捕まる。

`check` と同じことを手元でするには `./nix/scripts/verify.sh` を使う。`lock-age`・`closure-scan`・`head-diff` は、
表の script を手元で打てば同じ判定になる。

固定した版を変える PR では、書いた版が公式と合うかを、別の workflow が確かめる。合わないか確かめられなければ落ちる。新しい版があっても落ちず、
定期には流れない (新しい版は、Windows の runner の手順 `pin-updates` の知らせと、依存の更新の skill の候補で知る。
[`win/README.md`](../win/README.md#固定した版より新しい版の知らせ))。Actions の画面から手で流すと、同じ照合をやり直せる。

| workflow | 確かめること | 中身 |
| --- | --- | --- |
| `winget-versions.yml` | Windows の winget で固定した版 (OpenSSH・Google 日本語入力など) が winget にあるか | `check-winget-version.sh --pinned-only`。[`win/README.md`](../win/README.md#winget-の新しい版を確かめる) |
| `herdr-app-installers.yml` | herdr-app と herdr-core の固定した版の成果物 (どちらも Windows と Linux の 2 つ) と manifest が合うか・`Install-HerdrApp.ps1` が写した公式の install.ps1 が変わっていないか・固定した版の hc が、状態のフォルダに書けない会話から core を起こせない作りのままか (Windows) | `check-herdr-app-version.sh --pinned-only`・`check-herdr-app-installers.sh`・`Test-HerdrCoreDenyStart.ps1`。[`win/README.md`](../win/README.md#固定した版を上げる) |
| `codex-version.yml`・`claude-code-version.yml` | GitHub の release の digest と checksum の一覧 (Claude Code は署名も) が合うか。merge の後の main でも流れる | `check-codex-version.sh`・`check-claude-code-version.sh` の `--pinned-only` |
| `gcloud-version.yml` | Google Cloud CLI の固定した版が GCS にあるか | `check-gcloud-version.sh --pinned-only` |

Linux の herdr-core の package の build
(固定した sha256 で落とし、`hc --version` を版と照らす) は、`check` の `herdr-core-test` が見る ([前述](#herdr-core-hc-を-nix-で入れる))。Linux の herdr-app の
package の build (autoPatchelfHook の後に `herdr-app --version`・RUNPATH・フィードを見る) は `herdr-app-test` ([前述](#herdr-app-linux-を-nix-で入れる))。

git が追う `Cargo.lock` の既知の脆弱性は、別の workflow `.github/workflows/cargo-lock-vulns.yml` が、`Cargo.lock`・`Cargo.toml`・受け入れ・
`nix/flake.lock` を変える PR と main への push、毎朝 6:17 (JST) の定期実行で確かめる (`check-cargo-lock-vulns.sh`。
[前述](#cargolock-の既知の脆弱性-osv-scanner))。

Go の module (git が追う `go.mod` のあるディレクトリの全部) は、別の workflow `.github/workflows/go.yml` が、Go のコードと、そのテストが読む
ファイルを変える PR と main への push、毎週月曜 6:27 (JST) の定期実行で確かめる。中身は `./nix/scripts/check-go.sh` で、手元でも同じものを流せる
(要るのは mise だけ):

- `gofmt`・`go vet`・`golangci-lint` (設定は repo の root の `.golangci.yml`)・`govulncheck`・`go test`・Windows 向けの build を module ごとに流し、
  1 つ落ちても残りを流して、最後に落ちたものを並べる
- Go と道具の版は `.github/mise.toml` と `mise.lock` に固定する (root に置かないわけは、そのファイルの先頭)。上げるのは依存の更新の skill
- `go.mod` の `go` の行は下限なので、固定した版に合わせて上げない。nixpkgs の Go (package の build に使う) より新しくすると build が落ち、
  手元の Go より新しくすると、go がその版を落としに行く

文字で結ばれた所に付けた印 (`<name>.LINT.IfChange`・`<name>.LINT.ThenChange`) は、別の workflow `.github/workflows/ref-review.yml` が、
すべての PR と main への push で確かめる (repo の skill `pjp-dotfiles-ref-review` の `check_ifchange`。印の書き方と、PR で片方の塊
だけを変えていないか。決まりは repo の root の `AGENTS.md` の「コメント」「review」)。

## 検証

```sh
./nix/scripts/verify.sh
```

`nix flake check` → sandbox ビルド → 配置ファイル一覧 → 使い捨て `$HOME` への activate →
冪等性確認 → `~/dotfiles` 参照の残留チェック、までを一括で行う。実際の `$HOME` にも、手元の user systemd にも
触れない (activate へ渡す `XDG_RUNTIME_DIR` を使い捨ての `$HOME` の下へ向ける。CI の `check` と同じ)。

個別に実行する場合:

```sh
cd ~/ghq/github.com/pollenjp/dotfiles/nix
git add .                                  # git 解決なので untracked は見えない (後述)

nix flake check                            # 現在の system 向けに評価 + ビルド
nix flake check --all-systems --no-build   # 全 system を評価のみ (CI 向け)

# 配置されるファイルを事前に確認する
nix build '.#homeConfigurations."pollenjp@x86_64-linux".activationPackage' -o /tmp/hm
find -L /tmp/hm/home-files -mindepth 1     # ★ home-files は symlink なので -L が必須
```

### テスト

置き場所は次の 5 つで、どれも flake の `checks` に載せる（flake の外 `.github/scripts/` を確かめる `nix/tests/nix-ci-plan.test.sh`・`nix-check-shard.test.sh` 等だけは CI の `lint` ジョブが checkout の上で流す）。CI の `check` ジョブ（4 シャード並列。手元では `nix flake check ./nix`）が毎回通す。

- `nix/tests/<名前>.test.sh`・`<名前>.test.mjs`: bash・node で流すテスト。bootstrap や hook などの script の
  振る舞いや、設定ファイルの中身を確かめる（Linux だけ）
- `nix/tests/<名前>.toml`: テストが正本として照合する宣言仕様（3 エージェント × 2 OS のグローバル hook・機能回避策パリティ宣言マトリクス `nix/tests/agent-parity-matrix.toml`）。先頭の `#` コメントに「## 確かめること」を書く
- `nix/tests/<名前>.nix`: home の設定が作るもの（状態ファイル・`home.file` など）を確かめる。評価時の assert は
  全 system で流れ、`--all-systems --no-build` でも落ちる（外れた項目の名前がエラーに出る）。ビルドして
  確かめる項目は、そのランナーの system だけ
- `nix/pkgs/<道具>/*_test.go`: Go の道具のテスト（`<道具>-unittest` が、package を `doCheck = true` に戻して流す。Linux だけ）。静的解析は
  [CI](#ci) の `go.yml`
- `nix/pkgs/pjp-exe-exec-trace/test_*.py`: Python で書いたトレーサの unittest（ADR 012。Linux だけ）
- `nix/pkgs/pjp-ghq-pull/tests/*.rs`: Rust の pjp-ghq-pull のテスト。package の build の中の `cargo test` が流す
  （`pjp-ghq-pull-test`。全 system）。先頭の `//!` に「## 確かめること」を書くが、`check-test-headers.sh` は `*.rs` を
  読まない

何を確かめるかはここに写さず、各テストの先頭のコメント（unittest は module の docstring）の
「## 確かめること」にだけ書く。全部のテストの「## 確かめること」は、これで並べて読める:

```sh
./nix/scripts/check-test-headers.sh --show | less
```

流し方:

```sh
nix flake check ./nix                                                          # 全部 (home のビルドも)
nix build --no-link -L './nix#checks.x86_64-linux.bootstrap-claude-env-test'   # 1 本だけ
bash nix/tests/bootstrap-claude-env.test.sh                                    # サンドボックスの外で
node nix/tests/claude-footer-links.test.mjs                                    # mjs のテスト (node が要る)
```

1 本だけ流すときの check の名前は、各テストの先頭に書いてある。bash のテストは、
bash・jq・git・coreutils だけの Nix のサンドボックスで、確かめる script を引数で渡して流す。引数を省けば
repo の script を使うので、サンドボックスの外でも流せる（ほかに要るものは各テストの先頭にある）。

#### テストを足すとき

- 先頭のコメントに、check の名前と「## 確かめること」を書く（`*.test.sh` と `*.test.mjs` は流し方の 1 行も）。
  同じ種類の既存のテストの先頭を写すとよい。件数は書かない
- 「## 確かめること」の見出しと、その下の中身が無いテストは、CI の `lint` ジョブ（`check-test-headers.sh`）で
  落ちる。先頭のコメントは、1 行目（shebang の次）から空行を挟まずに続く `#`（`*.test.mjs` と `*_test.go` は `//`）の行で、
  unittest は module の docstring。手元では `./nix/scripts/check-test-headers.sh` で確かめる
- 判定の `grep -q` はパイプの先に置かない。`outerr "${d}" | grep -q …` は、grep が合って先に抜けると前の `cat` が
  SIGPIPE で終わり、pipefail で「合わない」に見える（前のコマンドが 2 回以上書くときだけ当たり、混んだ CI でたまに
  落ちる。TKT-155）。読むファイルを `grep` に直に渡すか（既存のテストの `seen` / `called`）、`grep -q … <<<"$(…)"`
  で渡す。パイプの先に置いたテストは、CI の `lint` ジョブ（`check-test-grep-q.sh`）で落ちる。手元では
  `./nix/scripts/check-test-grep-q.sh` で確かめる（shfmt と jq が無ければ `nix/` の devShell に入り直す）
- `nix/tests/` の直下にはテストと宣言仕様 (`*.toml`) だけを置く。読み方を知らない種類のファイルも `lint` で落ちる
  （テストが使うデータはディレクトリに入れる）
- グローバル hook や 3 エージェント間の機能回避策を追加・削除・変更したときは、同じ PR で
  `nix/tests/agent-parity-matrix.toml` も更新する（`agent-parity-matrix-test` と `win-runner` の
  `tests/agent_parity_matrix.rs` が Linux・Windows 両側の実物と双方向照合し、宣言ズレや未宣言追加を落とす）
- `nix/flake.nix` の `checks` に載せる（`nix/tests/<名前>.test.sh` は、ほかの道具が要らなければ `scriptTest` で足りる）
- 偽のコマンドの shebang は `$BASH` から作る。サンドボックスには `/usr/bin/env` が無い
- 「gh が無い」場合は、要るコマンドだけを symlink で並べた PATH で作る。GitHub の runner の
  `/usr/bin` や Nix の profile では、gh が bash・jq・git と同じディレクトリにあり、PATH から
  抜けないため
