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

ハブの会話で panel を開き忘れたときに、開かせる (開いていれば今の状況に書き直させる) ための入口。手順の正は
`pjp-hc-hub` の `references/panel.md` で、ここには写さない (写すと食い違う)。図の描き方は同じ skill の
`references/panel-figures.md`。

1. `pjp-hc-hub` をこの会話でまだ読んでいなければ読む (ハブの決まりと、panel の段落)
2. `references/panel.md` の「いつ使うか」で、panel を使えるハブ (mod のあるハブ) かを確かめる。使えなければ、そう 1 行で返して
   返答の文だけで進める
3. `pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'` を打つ (panel.md の「開く (まとめのペイン)」。開いていなければ
   開き、開いていれば開かずに控えと label の欠けを埋める)。出た行で進む先を決める。読む節は panel.md の見出しのとおり:
   - 「別の panel.json で開いている」と出た、panel が「見張れない」「ファイルが無い」と出たまま、控えに `terminalPane` が無い、の
     どれかなら「開き直す・置き場所を移す」で開き直す
   - 開いた・開いていたなら、ペインはそのままで、「書き方」と「チケット・進み具合・PR」で正本 (panel.json) を今の状況に書き直し、
     `pjp hub panel push --scratchpad '<この会話の scratchpad の絶対パス>'` で出す (「出す (push)」)
   - 道具が `知らない command: panel` と出したら (古い pjp-tools)、「開く (まとめのペイン)」の終わりの、前の手で開く
4. 答えていない問いがあれば「問いを出す」で問いのペインも出す
