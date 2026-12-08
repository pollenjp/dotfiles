# ユーザーレベルの指示

`~/.gemini/` の一部（`AGENTS.md` / `config/skills/` の公開 skill / `antigravity-cli/hooks/` / `antigravity-cli/statusline-command.sh`）は
**Nix (home-manager) 管理**で、dotfiles 本体（`$(ghq root)/github.com/pollenjp/dotfiles`）
の `nix/files/agents/` と `nix/files/claude/` から `/nix/store` 経由でビルド配置されている。
直接編集せず、リポジトリ側を編集して `~/dotfiles/setup --update`（または `home-manager switch`）で反映すること。

詳しい手順は、該当パスを編集しようとしたときに `PreToolUse` フック
（`~/.gemini/antigravity-cli/hooks/nix-managed-guard.sh`）が返す。

`~/.gemini/config/skills/` と `~/.gemini/config/rules/` には private リポジトリ
（`agent-skills-private` / 旧 `claude-skills`）から Antigravity (`agy`) 向けにビルド出力されたファイルも入る。
直接編集せず、作業クローン側を編集して `~/dotfiles/setup --steps bootstrap-agy-skills` で再出力し、commit すること。
どの環境でも使える公開の skill は public リポジトリ（`agent-skills`）から出力したもので、同じく作業クローン
（`$(ghq root)/github.com/pollenjp/agent-skills`）側で直し、`~/dotfiles/setup --steps bootstrap-agent-skills` で再出力する。
