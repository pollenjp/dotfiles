---
name: pjp-pack-hc
description: herdr-app と hc のハブ (pjp-hc-hub) の会話で、panel (herdr-app の mod pjp-hub-panel) を開き忘れた・開き直す・今の状況に書き直すとき、本筋の横からの問いに panel の Q&A だけで答えるとき、子の PR・MR の merge を頼まれたとき、merge の後に release まで行うときに、最初に読む
metadata:
  pjp-targets: claude
---

# hc の pack の入口

この pack の skill は、一覧では名前だけ (ハブ `~/h` でも)。ここで選び、Skill tool に名前を渡して呼ぶ。ハブの決まりと panel の手順は常駐の
`pjp-hc-hub`、子を立てる・別の repo を触るのは常駐の `pjp-hc-child`。

## pjp-hc-hub-panel

- いつ: mod `pjp-hub-panel` があるのに panel を開いていない・「panel を開いて」と言われた・panel が「見張れない」「ファイルが無い」と
  出たまま・ユーザーが `/pjp-hc-hub-panel` と打った
- 中身: panel が無ければ開き、あれば今の状況に書き直させる
- 呼び方: Skill tool で名前を呼ぶ・ユーザーは `/pjp-hc-hub-panel`。置き場所: dotfiles (`nix/files/claude/skills/pjp-hc-hub-panel`)

## pjp-hc-hub-panel-qa

- いつ: 本筋 (子を回す・方針の問いの答えを待つ・作業の途中) の横から、ユーザーが `/pjp-hc-hub-panel-qa <問い>` と打って問うた
- 中身: 答えは Q&A にだけ書き (前の項目への追いの問いは同じ項目に書き足す)、子・repo・ほかの節・問いのペイン・チケットの待ちは触らず、
  `❓` を元の要旨で付け直して本筋に戻る
- 呼び方: Skill tool で名前を呼ぶ・ユーザーは `/pjp-hc-hub-panel-qa <問い>`。置き場所: dotfiles
  (`nix/files/claude/skills/pjp-hc-hub-panel-qa`)

## pjp-merge-pr

- いつ: 子の PR・MR の merge を頼まれた
- 中身・使い分け: 主の入口 `pjp-pack-repo` の `pjp-merge-pr` の節を読む。merge の後は `pjp-hc-hub` の「3. repo の中を変えるとき (集約)」へ
  戻る
- 呼び方: Claude からは呼べない (`disable-model-invocation`)。ユーザーが `/pjp-merge-pr [PR・MR の URL か番号]` と打つ。
  置き場所: agent-skills (`skills/pjp-merge-pr`)

## pjp-release

- いつ: release の要る repo の子の PR を merge した後に、「release まで行うか」の問いに「する」と答えが届いた
- 中身・使い分け: 主の入口 `pjp-pack-repo` の `pjp-release` の節を読む。release は repo を変えるので、ハブは自分でせず子に頼む
  (`pjp-hc-hub` の `references/panel-steps.md` の「merge の後の release の問い」)。呼び方は pjp-release の SKILL.md の frontmatter に従う
- 置き場所: agent-skills (`skills/pjp-release`)
