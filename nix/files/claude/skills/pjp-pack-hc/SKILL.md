---
name: pjp-pack-hc
description: herdr-app と hc のハブ (pjp-hc-hub) の会話で、panel (herdr-app の mod pjp-hub-panel) を開き忘れた・開き直す・今の状況に書き直すとき、本筋の横からの問いに panel の Q&A だけで答えるとき、子の PR・MR の merge を頼まれたときに、最初に読む
metadata:
  pjp-targets: claude
---

# hc の pack の入口

常駐でない skill は、skill の一覧では名前だけになっている (説明が出ない)。ここで選び、名前で呼ぶ (Skill tool に
名前を渡せば、一覧に説明が無くても本文が読み込まれる)。この pack はハブ (`~/h`) でも説明つきにせず、名前だけのまま置く。

ハブの決まりと panel の手順そのものは、常駐の `pjp-hc-hub` (panel は `references/panel.md`)。子を立てる・別の repo を触るのは、
常駐の `pjp-hc-child`。この pack は、ハブで決まった操作をユーザーが `/` で名指しして呼ぶための入口を集める。

| すること | 呼ぶ skill |
| --- | --- |
| ハブの panel を開く・開き直して今の状況を書く (開き忘れたとき) | `pjp-hc-hub-panel` (ユーザーが `/pjp-hc-hub-panel` と打つ) |
| 本筋の横からの問いに、本筋を崩さず panel の Q&A だけで答える | `pjp-hc-hub-panel-qa` (ユーザーが `/pjp-hc-hub-panel-qa <問い>` と打つ) |
| 子の PR・MR を merge する (主の入口は repo の pack) | `pjp-merge-pr` (ユーザーが `/pjp-merge-pr [PR・MR の URL か番号]` と打つ) |

## pjp-hc-hub-panel

- いつ: herdr-app のハブの会話で、mod `pjp-hub-panel` があるのに panel を開いていないとき・ユーザーが「panel を開いて」と言ったとき・
  panel が「見張れない」「ファイルが無い」と出たままのとき。ユーザーが `/pjp-hc-hub-panel` と打ったとき
- 中身: `pjp-hc-hub` の `references/panel.md` の「開く」「開き直す・置き場所を移す」「書き方」「チケット・進み具合・PR」を指し、
  panel が無ければ開き、あれば今の状況に書き直させる (手順は写さない)
- 呼び方: Skill tool で `pjp-hc-hub-panel` を名前で呼ぶ。ユーザーは `/pjp-hc-hub-panel`
- 置き場所: dotfiles (`nix/files/claude/skills/pjp-hc-hub-panel`)

## pjp-hc-hub-panel-qa

- いつ: herdr-app のハブの会話で、ユーザーが本筋 (子を回す・方針の問いの答えを待つ・作業の途中) の横から問い、`/pjp-hc-hub-panel-qa <問い>`
  (問いを付けない `/pjp-hc-hub-panel-qa` も) と打ったとき
- 中身: 答えは `pjp-hc-hub` の `references/panel.md` の「Q&A」のとおり Q&A にだけ書き (書き方は写さない)、前の項目への追いの問いは同じ項目に
  書き足す。子・repo・ほかの節・問いのペイン・チケットの待ちは触らず、答えを待つ印 (`❓`) は元の要旨で付け直し、元の作業に戻る
- 呼び方: Skill tool で `pjp-hc-hub-panel-qa` を名前で呼ぶ。ユーザーは `/pjp-hc-hub-panel-qa <問い>`
- 置き場所: dotfiles (`nix/files/claude/skills/pjp-hc-hub-panel-qa`)

## pjp-merge-pr

- いつ: herdr-app のハブの会話で、ユーザーが子の PR・MR の merge を頼み、`/pjp-merge-pr [PR・MR の URL か番号]` と打ったとき
- 中身・使い分け: 主の入口 `pjp-pack-repo` (repo の手入れの pack) の `pjp-merge-pr` の節を読む。merge の後は `pjp-hc-hub` の「3. repo の中を変えるとき (集約)」(子の「merge の後にすること」と片付け) へ戻る
- 呼び方: Claude からは呼べない (`disable-model-invocation`)。ユーザーが `/pjp-merge-pr` と打つ
- 置き場所: agent-skills (`skills/pjp-merge-pr`)
