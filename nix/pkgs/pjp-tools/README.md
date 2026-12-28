# pjp-tools (ハブと子の道具)

herdr-app と hc の集約ハブ (`~/h`)・Orca の集約ハブ (`~/o`。`pjp hub init --flavor orca`) と、ハブが立てる子の会話が使う道具の Rust の workspace。設計は dotfiles-private の
ADR 124 (`docs/adr/124_*`) と spec (`docs/superpowers/specs/2026-11-28-hub-tools-public-design.md`)。

| crate | bin | 道具 |
| --- | --- | --- |
| `crates/pjp` | `pjp` | 入口。`pjp hub|child|mark|pack|render|mq|agent …` は同じディレクトリの `pjp-<道具>` を起こし、ほかの `pjp …` は private な claude-skills の shim (`pjp-skills`) へそのまま渡す |
| `crates/pjp-hc-hub` | `pjp-hub` | `pjp hub init|check|guard|hello|handoff-argv|handoff-wait|bake|panel|compact-guard` (ハブを作る・守る・会話の始めに点検する・ハブの handoff 用の `agent-selector` 起動引数を解決する・切り離した会話が動き出すのを待ち、フォルダの信頼の確認だけを承認する・panel の図を焼く・panel のまとめを開く・Q&A とメモを足す・正本を出す・印を読む)。`pjp hub panel push` は同じディレクトリの `pjp-mark` を打つ |
| `crates/pjp-hc-child` | `pjp-child`・`pjp-mark`・`pjp-pack`・`pjp-agent` | `pjp child …` (子を立てる・読む・送る・片付ける。`pjp child rules sync` は、子の運用ルールの既定 `assets/child-rules.md` を手元の変更を残して配る)・`pjp mark …` (space の名前と印。`pjp mark panel` は panel の正本を herdr-app の panel の写しと cc-pages に出す)・`pjp pack …` (pack の JSON)・`pjp agent level` (性能レベルと CLI から model と effort を引く) |
| `crates/pjp-mq` | `pjp-mq` | `pjp mq …` (同じ repo の PR の merge と release を、複数の会話から 1 本ずつ進める中央調停。GitHub を正とし、手元には承認の集まり・占有札・知らせだけを置く。次の 1 手は純関数 `decide` が決める。頭の形は `src/lib.rs`、置き場の形は `src/store.rs`、repo 側の設定の見本は `assets/mq.toml`、手元設定の既定テンプレートは `assets/user-mq.toml`、ホストだけの値の見本は `assets/host-mq.toml`)。知らせの箱の形と読み書きは `crates/pjp-hc-child` の `mqbox` で、`pjp mark hook prompt` も同じものを読む |
| `crates/pjp-render` | `pjp-render` | `pjp render …` (skill と共通指示の条件ブロックの render・`check`・private な skill から public な写しを作る `export-public`・agy の skill の一覧の大きさを見る `agy-list`)。std だけの crate で、Windows の runner (`win/runner`) も path で直に読む (runner の Release の key にこの dir と、値を継ぐ workspace の `Cargo.toml` も入る) |
| `crates/pjp-panel-schema` | — | ハブの panel (herdr-app の mod `pjp-hub-panel`) の panel.json の欄の決まり (`panel.schema.json`。mod の `panel-schema.js` はその写し) と、それに照らす検査・図の参照 (image の src とミニ絵の行) の読み書き・ユーザーが付けた印 (× と押した段) の当て方。`pjp hub panel` の `check`・`marks`・`qa`・`memo` と `pjp mark panel`・`pjp mark hook stop`・`pjp hub bake` が読む。mod の `panel-check.js` と同じ行を出すかは、両方の試験が `tests/cases.json` で見る (merge の段の answer は、mod の `merge-step.js` と `tests/merge-answer.json` で見る) |
| `crates/pjp-core` | — | 土台 (OS の違い・終了コード・置き場所・外のコマンド・hc と herdr-app の起こし方と panel の写しの置き場所・`hub.toml` の共通検証と `[handoff]` 規則・性能レベルの対応表 (正本 `assets/agent-levels.toml`)・時刻・private な足し分があるか) |

使い方は skill (`nix/files/claude/skills/pjp-hc-hub`・`pjp-orca-hub`・`pjp-hc-child`・`pjp-hc-hub-panel`・`pjp-hc-hub-panel-qa`) と、各道具の `--help`。

## どこから来たか

claude-skills (private) の `skills/pjp-hc-hub/rust`・`skills/pjp-hc-child/rust`・`crates/pjp-core` から移した (ハブの雛形 `assets/hub` と
子の claude の引数 `assets/claude-args.toml` も)。`crates/pjp-core` は claude-skills の `crates/pjp-core` から分かれた写しで、claude-skills に
残る private な道具 (pjp ticket など) の土台とは別々に育つ (claude-skills の shim 専用の clone・toolchain は写していない)。コメントの
「spec §n」は、移す前の設計 (claude-skills の `docs/superpowers/specs/2026-11-15-windows-herdr-app-hc-design.md`) を指す。

private な足し分 (Dev Tracker・Notion・解説動画) は claude-skills に残る。公開の道具は足し分を前提にせず、足し分があるとき
(`pjp-skills` が PATH か `<CARGO_HOME か ~/.cargo>/bin/` にある) だけ、その案内を出す。

## 配り方

- Linux: `default.nix` の package。home-manager は `nix/home/modules/pjp-tools.nix` が、hc が入るホスト (`dotfiles.herdrCore.enable`)・
  claude-skills の道具を使うホスト (`dotfiles.privateSkills.enable`)・エージェント (Claude Code・agy・Codex) のどれかを使うホストに入れる
  (setup の `bootstrap-*-skills.sh` が `nix/scripts/agent-render.sh` から `pjp render` で skill を render する)。home-manager の build が
  skill と共通指示を render するときは、pjp-render の crate だけを作る package (`default.nix` に `crate = "pjp-render"`。flake の
  `packages.pjp-render`) を使う
- Windows: CI (`.github/workflows/pjp-tools-release.yml`) が、この workspace の git の tree の hash (key) ごとの Release に exe を置き、runner の
  手順 `pjp-tools` が確かめて `%LOCALAPPDATA%\dotfiles\bin\` に置く (win/README.md の「ハブと子の道具 (pjp-tools)」)

## 直す

```sh
cd nix/pkgs/pjp-tools
nix develop ../..#pjp-tools --command cargo test --workspace
nix develop ../..#pjp-tools --command cargo clippy --workspace --all-targets -- -D warnings
nix develop ../..#pjp-tools --command cargo fmt --all
```

- 試験は CI でも流れる: Linux と macOS は nix の checks (`pjp-tools-test`・`pjp-tools-lint`)、Windows は `.github/workflows/pjp-tools.yml`
- hc と herdr-app の CLI は `pjp_core::herdr::command` で起こす (`Cmd::new("hc")` を直に書かない)。ホームを今のフォルダにして起こし、hc が自動で起こす
  core に、道具の今のフォルダ (ハブや子の worktree) を受け継がせない (受け継ぐと Windows ではその worktree を消せなくなる。win/README.md の
  「hc の core の今のフォルダ」)。フォルダに頼る hc は、絶対パスの `--cwd` か `--on` を付ける (hc は `--on` も `--cwd` も無い `hc run`・`hc exec`・
  `hc file` に、自分の今のフォルダを既定の cwd として送る)
- 本物の hc で試すときの守り (ユーザーの core と herdr-app に触らない) は、nix/README.md の「ハブと子の道具 (pjp-tools)」
- 依存を足す・上げるときは、公開から 7 日以上たった版にする (`Cargo.toml` の冒頭)
- 個人の値 (ユーザー名・ホスト名・機器名・tailnet の IP・公開鍵・メール) と、Dev Tracker のチケットの ID・URL を書かない (公開の repo)。
  試験の値は作った名前 (`host-a`・`wsl1`・`user`・`ABC-1` など) にする
