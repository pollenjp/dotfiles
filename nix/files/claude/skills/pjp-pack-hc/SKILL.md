---
name: pjp-pack-hc
description: herdr-app と hc のハブ (pjp-hc-hub) の会話で、panel (herdr-app の mod pjp-hub-panel) を開き忘れた・開き直す・今の状況に書き直すとき、本筋の横からの問いに panel の Q&A だけで答えるとき、子の PR・MR の merge を聞く前・頼まれたとき、release まで行うときに、最初に読む
metadata:
  pjp-targets: claude agy
---

# hc の pack の入口

<!-- @agent: agy -->
この pack の skill は、skill の一覧に出ない。ここで選び、隣の `../<名前>/SKILL.md` (この SKILL.md のある dir から見た場所) を読んで従う。
<!-- @else -->
この pack の skill は、一覧では名前だけ。ここで選び、Skill tool に名前を渡して呼ぶ。
<!-- @end -->
ハブの決まりと panel の手順は常駐の `pjp-hc-hub`、子を立てる・別の repo を触るのは常駐の `pjp-hc-child`。

## pjp-hc-hub-panel

- いつ: mod `pjp-hub-panel` があるのに panel を開いていない・「panel を開いて」と言われた・panel が「見張れない」「ファイルが無い」と
  出たまま・ユーザーが `/pjp-hc-hub-panel` と打った
- 中身: panel が無ければ開き、あれば今の状況に書き直させる

## pjp-hc-hub-panel-qa

- いつ: 本筋 (子を回す・方針の問いの答えを待つ・作業の途中) の横から、ユーザーが `/pjp-hc-hub-panel-qa <問い>` と打って問うた
- 中身: 答えは Q&A にだけ書き (前の項目への追いの問いは同じ項目に書き足す)、子・repo・ほかの節・問いのペイン・チケットの待ちは触らず、
  `❓` を元の要旨で付け直して本筋に戻る

## pjp-merge-pr

- いつ: 子の PR・MR の merge を頼まれた
- 中身・使い分け: 主の入口 `pjp-pack-repo` の `pjp-merge-pr` の節を読む。merge の後は `pjp-hc-hub` の「3. repo の中を変えるとき (集約)」へ
  戻る
- 呼び方: 自分からは使わない (`disable-model-invocation`)。ユーザーが `/pjp-merge-pr [PR・MR の URL か番号]` と打つ

## pjp-release

- いつ: 子の PR の merge を聞く前 (release の要る repo かと次の版の見込みを見て、release するかも同じ問いで聞く)・release を出す答え
  (`… -> merge して release は…`・`… release -> …`) が届いた
- 中身・使い分け: 主の入口 `pjp-pack-repo` の `pjp-release` の節を読む。聞き方は `pjp-hc-hub` の `references/panel-steps.md` の
  「merge と release を 1 つの問いで聞く」。release は repo を変えるので、ハブは自分でせず子に頼む (`pjp-hc-hub` の
  `references/panel-steps.md` の「release を進める」)。呼び方は pjp-release の SKILL.md の frontmatter に従う
