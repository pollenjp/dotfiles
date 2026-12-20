# ここは集約ハブ (T3 Code)

このディレクトリ (Windows では `%USERPROFILE%\t3-hub`) と、T3 Code の worktree のスレッドがここから切った worktree
(`~/.t3/worktrees/t3-hub/…`) は、T3 Code の会話の受け口 (ハブ) で、コードを持たない。会話を 1 つずつ worktree に分けるためだけに
git 管理している。

- 会話を始めたら、最初に `pjp hub hello` を打ち、skill `pjp-t3-hub` を読んで、その手順で動く (T3 Code の会話は env に
  `T3CODE_THREAD_ID` があり、hello は「T3 のスレッド」の行を出す)
- 質問には、repo を読んで答える。読むだけなら子は立てない
- repo の中 (コード・設定・文書) を変えるときは、自分では直さない。直す repo ごとに、T3 につないだマシンに子のスレッドを立てて任せる
  (`pjp-t3-hub`)。repo の外にあるこのマシンの設定は、ハブで直してよい (それぞれの確認の決まりはそのまま)
- ハブの中にも repo の中にも、ファイルを作らない。作業用のファイルは scratchpad に置く (ファイル書き込み道具は hook の
  `pjp hub guard` が止める。PowerShell や Bash で書いても同じ決まり)

このファイルは `pjp-t3-hub` の `pjp hub init --flavor t3` が書いた (dotfiles の Windows の runner の手順 t3-hub が打つ)。直すときは
dotfiles の雛形 (`nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/t3/AGENTS.template.md`) を直す。merge の後に dotfiles の runner が
`pjp hub init --flavor t3` を打ち直すと、ここに写る。
