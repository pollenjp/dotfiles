# dotfiles

Nix home-manager で配置する。リポジトリ本体は `~/ghq/github.com/pollenjp/dotfiles` に置き、
日々の操作は `~/dotfiles/setup` から行う（`~/dotfiles` はローカル専用 flake の置き場所）。
手順は [`nix/README.md`](./nix/README.md)。

| パス | 中身 |
| --- | --- |
| [`nix/`](./nix/README.md) | home-manager の flake と `setup.sh`。対象は Linux / macOS / WSL |
| [`win/`](./win/README.md) | Windows 側のアプリの設定（Orca など）。WSL の `~/dotfiles/setup --update` が `/mnt/c` へコピーして配る。新しい Windows で最初に流す bootstrap（[`win/bootstrap/Install-Bootstrap.ps1`](./win/README.md#bootstrap-新しい-windows-で最初に流す)。WSL は要らない。既定の形は gh にログインせず public な dotfiles だけで動き、`-Gh` で gh の導入とログインを足し、`-Private` で pollenjp の private な repo も使う）と、Windows の側で確かめて揃える Rust の runner（[`win/runner/`](./win/README.md#runner-windows-の側で確かめて揃える)。PowerShell の `dotfiles check`・`dotfiles apply`）もここ |
| [`CLAUDE.md`](./CLAUDE.md) | この repo で作業する agent（Claude Code・Antigravity・Codex CLI）への決まり。本文は [`AGENTS.md`](./AGENTS.md)（`CLAUDE.md` はそれを読み込む 1 行）。PR を出す前に流す review の skill は `.claude/skills/pjp-dotfiles-ref-review/` |

決めたことと、その理由の記録（ADR）と設計の文書（spec・実装計画）は、この repo（public）には置かず、private な
[pollenjp/dotfiles-private](https://github.com/pollenjp/dotfiles-private) の `docs/` に置く（[`CLAUDE.md`](./CLAUDE.md)）。
コードのコメントや README の「ADR NNN」は、そこの `docs/adr/` の ADR を指す。

ssh の接続先は private な [pollenjp/dotfiles-private](https://github.com/pollenjp/dotfiles-private) の `ssh/` に置き、
`setup` が `~/.ssh/config.d/` へ張り、Windows の `%USERPROFILE%\.ssh` へはコピーする
（[ADR 016](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/016_ssh_config_from_dotfiles_private_20261012T131912JST/README.md)）。

実機のホストの定義と値も dotfiles-private の `nix/hosts/<user>@<hostname>.nix` に置き、登録した PC では `setup` が `--host` なしで
そのホストを選ぶ（[ADR 026](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/026_dotfiles_private_hosts_20261020T215857JST/README.md)。登録は Claude Code の
`pjp-dotfiles-register-host` skill）。public の登録簿（`nix/hosts/default.nix`）には型（`<user>@<system>`）と検証用の `sandbox` だけを
置き、dotfiles-private を読めない PC は `~/dotfiles/flake.nix` に足したホスト（`tmp`）に値を書く。どちらも無ければ `setup` は推測せずに
止まり、選べる道を出す（[ADR 027](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/027_stop_guessing_host_20261021T143517JST/README.md)）。
SSH 鍵も gh のログインもまだの新しい WSL の PC は、`setup-local-flake.sh --initial` で `~/dotfiles/flake.nix` に初期用のホスト
（`initial`）を書いて当て、Windows のアプリまで入れてから登録し、登録したら外す（[ADR 045](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/045_wsl_initial_host_20261108T121659JST/README.md)・
[`nix/README.md`](./nix/README.md#新しい-wsl-の-pc)）。
登録した全 PC に効かせる値（mise の遅延を期間付きで緩める上書きなど）は、dotfiles-private の `nix/shared/*.nix` に置く
（[`nix/README.md`](./nix/README.md#dotfiles-private-に登録したホスト)）。

Claude Code・Antigravity・Codex CLI の skill のうち、どの環境でも使える公開の skill は public な
[pollenjp/agent-skills](https://github.com/pollenjp/agent-skills) に置き（Claude Code の plugin `pjp` としても入れられる）、dotfiles のマシンには
`setup` の手順 `bootstrap-agent-skills`（Windows は runner の `*-agent-skills`）が clone から、dotfiles の skill と同じ形で配る
（[`nix/README.md`](./nix/README.md#公開の-skill-置き場-agent-skills) の「公開の skill 置き場 (agent-skills)」。dotfiles のマシンでは plugin を入れない）。
dotfiles の道具と一緒に直す skill は [`nix/files/claude/skills/`](./nix/files/claude/skills/README.md) に置く。

集約ハブ `~/h` は herdr-app と hc のハブで、Windows では runner が公開の `pjp hub init` で作る（[`win/README.md`](./win/README.md)）。
Orca の会話の集約ハブ `~/o` も、同じ道具の `pjp hub init --flavor orca` で作る（[`win/README.md`](./win/README.md#orca-のハブ-o) の「Orca のハブ (~/o)」）。
T3 Code の会話の集約ハブ `~/t3-hub` も、同じ道具の `pjp hub init --flavor t3` で作る（[`win/README.md`](./win/README.md#t3-code-のハブ-t3-hub) の「T3 Code のハブ (~/t3-hub)」）。
WSL・Linux の herdr の TUI（旧 herdr）とそのハブ・子の仕組みはやめた（[`nix/README.md`](./nix/README.md#旧-herdr-をやめた) の「旧 herdr をやめた」）。
Windows の herdr の TUI（winget の `Herdr.Herdr`）もやめた（[`win/README.md`](./win/README.md#herdr-の-tui-をやめた) の「herdr の TUI をやめた」）。

> 以前は `~/dotfiles` に clone して `./main.bash setup` で symlink を張る旧経路もあった
> （Windows の Git Bash もこれを使っていた）。
> [ADR 013](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/013_remove_legacy_tree_20261007T015646JST/README.md) で削除し、
> Git Bash の設定は管理しなくなった。旧経路のファイルは `4a54c96` までの履歴にある。
