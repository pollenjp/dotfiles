# ここは集約ハブ (Orca)

このディレクトリ (Windows では `%USERPROFILE%\o`) と、Orca がここから切った worktree (`~/orca/workspaces/o/…`) は、Orca の
会話の受け口 (ハブ) で、コードを持たない。会話を 1 つずつ worktree に分けるためだけに git 管理している。

- 会話を始めたら、最初に `pjp hub hello` を打ち、skill `pjp-orca-hub` を読んで、その手順で動く (Orca の端末の会話は env に
  `ORCA_WORKTREE_ID` があり、hello は「Orca の worktree」の行を出す)
- 質問には、repo を読んで答える。読むだけなら子は立てない
- repo の中 (コード・設定・文書) を変えるときは、自分では直さない。直す repo ごとに Orca の子 worktree を立て、子の agent に任せる
  (`pjp-orca-hub`)。repo の外にあるこのマシンの設定は、ハブで直してよい (それぞれの確認の決まりはそのまま)
- ハブの中にも repo の中にも、ファイルを作らない。作業用のファイルは scratchpad に置く (ファイル書き込み道具は hook の
  `pjp hub guard` が止める。PowerShell や Bash で書いても同じ決まり)

このファイルは `pjp-orca-hub` の `pjp hub init --flavor orca` が書いた (dotfiles の Windows の runner の手順 orca-hub が打つ)。直すときは
dotfiles の雛形 (`nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/orca/AGENTS.template.md`) を直す。merge の後に dotfiles の runner が
`pjp hub init --flavor orca` を打ち直すと、ここに写る。
