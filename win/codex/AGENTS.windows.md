# ユーザーレベルの指示

この PC は Windows (Codex CLI `codex` は Windows のネイティブ実行ファイルとして動く)。`%USERPROFILE%\.codex\` の `AGENTS.md`・
`skills\`・`hooks\`・`hooks.json` の dotfiles 管理エントリ、および `config.toml` の `project_doc_fallback_filenames` は、
dotfiles の Windows の runner (`win/runner/`。PowerShell の `dotfiles apply`) が配ったもの。Nix (home-manager) と
`~/dotfiles/setup` は無い。

- 直接編集せず、repo の側を直して PR にする (repo の作業は Linux の子に任せる)。merge の後、Windows の clone
  (`%USERPROFILE%\ghq\github.com\pollenjp\<repo>`) を pull して `dotfiles apply` で配り直す
- この `AGENTS.md` は組み立てた写し。直すのは dotfiles の `nix/files/agents/INSTRUCTIONS.md` (共通の部分) か `win/codex/AGENTS.windows.md`
  (この冒頭)。`skills\` は dotfiles と `agent-skills-private` (旧 `claude-skills`)・`agent-skills` の clone から Codex 向けにビルド出力した実体ファイルで、
  runner が写したファイルを変えると次の apply が衝突として知らせる
- hook は runner が写した `hooks\dotfiles-codex.exe` が動かす。入れたのは Linux の guard のうち Windows 向けの 4 件だけ
  (どれを入れたかは dotfiles の `win/README.md` の「Codex CLI の設定」)
- `x` / `codex-git` 経由で起動した Codex の git は、ラッパーの `GIT_CONFIG_*` と `GCM_INTERACTIVE=never` で commit・tag を無署名にし、
  GitHub へは gh の資格情報 (HTTPS) で通す (1Password の SSH の鍵を使わない)。GitHub の操作は gh で打つ
