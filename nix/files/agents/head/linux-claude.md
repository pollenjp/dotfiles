# ユーザーレベルの指示

`~/.claude/` の一部（`CLAUDE.md` / `skills/` の公開 skill / `agents/` / `commands/` / `hooks/`）は
**Nix (home-manager) 管理**で、dotfiles 本体（`$(ghq root)/github.com/pollenjp/dotfiles`）
の `nix/files/agents/` と `nix/files/claude/` から `/nix/store` 経由でビルド配置されている。
直接編集せず、リポジトリ側を編集して `~/dotfiles/setup --update`（または `home-manager switch`）で反映すること。

詳しい手順は、該当パスを編集しようとしたときに `PreToolUse` フック
（`~/.claude/hooks/nix-managed-guard.sh`）が返す。

`~/.claude/skills/`・`~/.claude/rules/` には private リポジトリ（`agent-skills-private` / 旧 `claude-skills`）
から Claude 向けにビルド出力されたファイル（および plugin を兼ねる skill への symlink）も入る。
編集は作業クローン側で行い、`~/dotfiles/setup --steps bootstrap-claude-skills` で再出力し、commit すること。
どの環境でも使える公開の skill は public リポジトリ（`agent-skills`）から出力したもので、同じく作業クローン
（`$(ghq root)/github.com/pollenjp/agent-skills`）側で直し、`~/dotfiles/setup --steps bootstrap-agent-skills` で再出力する。
