# ユーザーレベルの指示

`~/.gemini/` の一部（`AGENTS.md` / `config/skills/` の公開 skill / `antigravity-cli/hooks/` / `antigravity-cli/statusline-command.sh`）は
**Nix (home-manager) 管理**で、dotfiles 本体（`$(ghq root)/github.com/pollenjp/dotfiles`）
から `/nix/store` 経由で配置されている。
直接編集せず、リポジトリ側を編集して `~/dotfiles/setup --update`（または `home-manager switch`）で反映すること。

詳しい手順は、該当パスを編集しようとしたときに `PreToolUse` フック
（`~/.gemini/antigravity-cli/hooks/nix-managed-guard.sh`）が返す。

`~/.gemini/config/skills/` には private リポジトリ（`claude-skills`）の作業クローンへの symlink も
混ざる。そちらは直接編集してよいが、実体はクローンなので **commit が要る**。
`~/.gemini/config/rules/` のファイルは `claude-skills/rules/` から生成されるため、編集は `claude-skills` 側で行うこと。
