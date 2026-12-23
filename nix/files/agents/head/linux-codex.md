# ユーザーレベルの指示

`~/.codex/` の `AGENTS.md`・`skills/`・`hooks/` の多くは repo から配った写し。直接編集せず、元の repo の
作業クローン (`$(ghq root)/github.com/pollenjp/<repo>`) を直して配り直す。

- dotfiles の `nix/files/agents/`・`nix/files/claude/`: Nix (home-manager) が `/nix/store` から張る。`~/dotfiles/setup --update` (または
  `home-manager switch`) で反映する。張られたパスを編集しようとすると、hook (nix-managed-guard) が止めて詳しい手順を返す
- `agent-skills-private` (旧 `claude-skills`。private な skill): `~/dotfiles/setup --steps bootstrap-codex-skills` で再出力し、commit する
- `agent-skills` (どの環境でも使える公開の skill): `~/dotfiles/setup --steps bootstrap-agent-skills` で再出力する
- `~/.codex/config.toml` と `~/.codex/hooks.json` は、`bootstrap-codex-{config,hooks}.sh` が一部のキーを管理する
