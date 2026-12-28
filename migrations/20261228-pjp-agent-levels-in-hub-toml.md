---
id: 20261228-pjp-agent-levels-in-hub-toml
title: 子の運用ルールの対応表を手で直していたら、直した組を hub.toml の [levels] へ移す
os: [linux, wsl, macos, windows]
phase: post-apply
mode: confirm
condition: "~/.config/pjp/child-rules.md の CLI 別 (model, effort) 対応表を手で書き換えているホストのみ"
---

## 対象条件

手元の `~/.config/pjp/child-rules.md` (Windows は `%USERPROFILE%\.config\pjp\child-rules.md`) の「CLI 別 `(model, effort)` 対応表」の組を、配った既定から書き換えているホスト。ほかの節だけを直しているホストと、直していないホストは当たらない。

この版から、性能レベルの model と effort は、`pjp child new --level` と `pjp mq` が、`pjp` に入っている表から引く。`child-rules.md` の表はその写しなので、手で直した組は効かない。

## 手順

1. 直した組があるかを見る。1 つ目が効いている表で、2 つ目が出す本文の表が手元の写し

   ```sh
   pjp agent level
   pjp child rules
   ```

2. 残したい組だけを、`~/.config/pjp/hub.toml` に model と effort の両方で書く (書いた組だけが替わる)

   ```toml
   [levels.L3]
   claude = { model = "claude-opus-5-6", effort = "xhigh" }
   ```

3. `child-rules.md` は、`setup` か `dotfiles apply` が衝突を出したときの 2 つのコマンド (既定を取り込む `pjp child rules sync --force`・手元を残す `--accept-local`) のどちらかで決める

## 確認方法

`pjp agent level` の、書いた組の行に「← hub.toml の [levels.…]」が付くこと。
