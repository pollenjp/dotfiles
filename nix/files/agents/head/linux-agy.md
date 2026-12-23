# ユーザーレベルの指示

`~/.gemini/` の `AGENTS.md`・`config/skills/`・`config/rules/`・`antigravity-cli/hooks/`・`antigravity-cli/statusline-command.sh` の多くは repo から配った写し。直接編集せず、元の repo の
作業クローン (`$(ghq root)/github.com/pollenjp/<repo>`) を直して配り直す。

- dotfiles の `nix/files/agents/`・`nix/files/claude/`: Nix (home-manager) が `/nix/store` から張る。`~/dotfiles/setup --update` (または
  `home-manager switch`) で反映する。張られたパスを編集しようとすると、hook (nix-managed-guard) が止めて詳しい手順を返す
- `agent-skills-private` (旧 `claude-skills`。private な skill と rules): `~/dotfiles/setup --steps bootstrap-agy-skills` で再出力し、commit する
- `agent-skills` (どの環境でも使える公開の skill): `~/dotfiles/setup --steps bootstrap-agent-skills` で再出力する
<!-- @host: privateSkills -->

話題ごとの skill は、skill の一覧に出ない (一覧には話題の入口 `pjp-pack-<話題>` が出る)。名前で指された `pjp-…` の skill が一覧に無ければ、
`~/.gemini/config/skills/<名前>/SKILL.md` を読んで従う。
<!-- @end -->
