---
name: pjp-hc-hub-panel
description: >-
  herdr-app のハブ (`HC_TERMINAL_ID` があり、ハブかその worktree にいる会話) で、panel (herdr-app の mod `pjp-hub-panel` の
  まとめのペイン) を開く・開き直して今の状況を書くときに使う。ユーザーが `/pjp-hc-hub-panel` と打った・「panel を開いて」と
  言ったとき、mod があるのに panel を開いていないと気づいたとき、panel が「見張れない」「ファイルが無い」と出たままのときに読む
metadata:
  pjp-pack: hc
---

# pjp-hc-hub-panel

panel を開き忘れたときに開かせ、開いていれば今の状況に書き直させる入口。手順の正は `pjp-hc-hub` の `references/panel.md` と
`references/panel-open.md`。

1. `pjp-hc-hub` をこの会話でまだ読んでいなければ読む
2. `pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'` を打つ (開いていれば開かず、控えと label の欠けを埋める)。
   「panel は使わない」と出たら、そう 1 行で返して返答の文だけで進める。ほかの行は `panel-open.md` の「開く (まとめのペイン)」の表のとおりに
   する。「別の panel.json で開いている」と出た、panel が「見張れない」「ファイルが無い」と出たままなら「開き直す・置き場所を移す」で
   開き直す
3. `panel.md` のとおり正本を今の状況に書き直し、`pjp hub panel push --scratchpad '<…>'` で出す
4. 答えていない問いがあれば `panel.md` の「問いを出す」で問いのペインも出す
