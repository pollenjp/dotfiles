# 元にするホストが公開の登録簿から消えた PC

`pollenjp@wsl`・`pollenjp@wsl-no-1password`・`pollenjp@laptop` で当てていて、まだ登録していない PC だけが読む。今の本体にはそのホストが無いので、
draft・compare は 3 で落ちる。消す前の本体を写し、その `nix/` を draft と compare の `--nix-dir` に渡す (merge のあとの比べ直しも同じ写しで行う)。

```sh
# 実機の行を消した merge の 1 つ目の親 (--first-parent --diff-merges=first-parent が無いと、merge の中の途中の版を引く)
rev=$(git -C <本体> log -1 -s --first-parent --diff-merges=first-parent --format=%H -S'"pollenjp@wsl" = mkHome' -- nix/hosts/default.nix)^1
mkdir -p <scratchpad>/pre-stage3 && git -C <本体> archive "${rev}" nix | tar -x -C <scratchpad>/pre-stage3
bash <p> draft --base pollenjp@wsl --nix-dir <scratchpad>/pre-stage3/nix --out <scratchpad>/draft/<名前>.nix
```

- どのホストで当てていたか分からなければ、写しの本体の `pollenjp@laptop` (署名あり) と `pollenjp@x86_64-linux` (署名なし) なども候補に並べる
- 写しの本体は Dev Tracker の既定が true (今は false)。前の雛形の `local` が `devTracker.enable` を書いていなかった PC では下書きに出ず、登録すると黙って
  off になる。`grep -c 'タスク管理' ~/.claude/CLAUDE.md` が 1 以上 (今 Dev Tracker を使っている) なら、下書きに `claude.devTracker.enable = true;` があるかを
  確かめ、無ければ足す (消す前の本体で比べるので、旧い名前で書く。今の本体も受ける)
