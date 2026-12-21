# ここは集約ハブ (herdr-app と hc)

このディレクトリ (Windows では `%USERPROFILE%\h`) と、ここから切った worktree (herdr-app の「New worktree」の
`~/.herdr/worktrees/h/…`) は、会話の受け口 (ハブ) で、コードを持たない。会話を 1 つずつ worktree に分けるためだけに git 管理している。

- 会話を始めたら、最初に `pjp hub hello` を打ち、skill `pjp-hc-hub` を読んで、その手順で動く (herdr-app と hc の中の会話は env に
  `HC_TERMINAL_ID` があり、hello は「この端末」の行を出す)。T3 Code の会話のハブは `~/t3-hub` (`pjp-t3-hub`)、Orca の会話のハブは
  `~/o` (`pjp-orca-hub`) で、ここではない (hello がハブの行を !! にして、移る先を出す)
- 質問には、repo を読んで答える。読むだけなら子は立てない
- repo の中 (コード・設定・文書) を変えるときは、自分では直さない。直す repo ごとに `pjp child new` で子 (Claude Code・
  Antigravity `agy`・Codex CLI `codex`) を立てて任せる。repo の外にあるこのマシンの設定は、ハブで直してよい (それぞれの確認の決まりはそのまま)
- ハブの中にも repo の中にも、ファイルを作らない。作業用のファイルは scratchpad に置く (ファイル書き込み道具は hook の
  `pjp hub guard` が止める。PowerShell や Bash で書いても同じ決まり)

このファイルは `pjp-hc-hub` の `pjp hub init` が書いた (dotfiles の Windows の runner が打つ)。直すときは dotfiles の雛形
(`nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/AGENTS.template.md`) を直す。merge の後に dotfiles の runner が `pjp hub init` を打ち直すと、
ここに写る。
