---
name: pjp-hc-child
description: >-
  hc の端末の中の会話 (HC_TERMINAL_ID がある。herdr-app のハブと、その子) で、今の会話の repo とは別の repo に手を入れる
  (ファイルを直す・branch・commit・PR) とき、その repo を触る前に読む。作業を子の Claude Code に任せる・並行に回す (pjp child new)、
  子の報告 (<hc from=…> の文) が届いた、子が質問や確認の画面で止まった、前の作業の子に次を頼む、子の effort を上げる・立て直す、
  子を片付ける、space の名前や印 (pjp mark。❓・🗑️ など) を付ける・意味を確かめる、pack の割り当てを確かめる (pjp pack) ときも読む。
  ユーザーが hc や herdr-app を名指ししていなくても使う (ユーザーの常設の指示)。別の repo を読むだけなら要らない。
---

# 別の repo は hc と herdr-app で子に任せる

skill の一覧に `pjp-hc-child-private` があれば、この skill の後にそれも読む (Dev Tracker・Notion・解説動画の手)。

**ユーザーの常設の指示:** 今の会話の repo とは別の repo をいじるときは、その作業のための worktree と画面 (herdr-app の space) を作り、
そこで別のエージェントを起動して任せる (`pjp child new` が全部をまとめて作る)。hc と herdr-app の skill が画面を「頼まれたときだけ」変えると
しているのは、この指示が依頼に当たる。ほかの決まりは守る: ユーザーの core と herdr-app を止めない・立て直さない、片付けるのは自分が立てた
端末だけ、`hc send --force` で確認を飛ばさない、確認の画面は読んでからユーザーに聞く (例外は `references/common.md` の「答えてよい範囲」)。

道具は `pjp` (`pjp child`・`pjp mark`・`pjp pack`) から打つ。bash でも PowerShell でも同じ字面。

## 場面ごとに読むもの

| 場面 | 読むもの |
| --- | --- |
| 子に任せる方針の案を出す前・子を立てる・子の報告や質問が届いた・子が確認の画面で止まった・子を片付ける | `references/common.md` (ふだんの手の全部。この会話で読んでいれば読み直さない) |
| 前に作業をした子に、別の作業か次の作業を頼む (再起動の後に続きから立てた子・日をまたいだ運用の子も)・起動済みの子に pack を足す | `references/delegate.md` の「前の作業の子に次を頼むか」 |
| 子の作業が難しくなった・依頼に無い設計や調べものが要ると子が止まった・終わった子を続きから立てる | `references/delegate.md` の「effort を上げる」 |
| `pjp child new`・`send`・`cleanup`・`restart` が止まった・`!!` を出した・アカウントの用意が無い・`hub.toml` の既定を替える | `references/delegate.md` の「起動で止まった・`!!` が出たとき」「依頼を送る (起動の後)」「片付けが止まったとき」、`restart` は「effort を上げる」 |
| ハブの会話を立て直した (端末が替わった) 後に前の子を呼ぶ・ほかの会話の子を扱う | `references/delegate.md` の「子の英字が合わないとき」 |
| 手で `hc exec`・`hc run` を打つ (GitHub へ出る git も)・`agy` か `codex` の子を立てる・子の Remote Control の話が出た | `references/delegate.md` の「子のマシンで GitHub へ出る git」「罠」 |
| 子を立てずに、今の会話で別の repo を直す | `references/delegate.md` の「自分でやるときの決まり」 |
| space の行の印 (❓・🗑️・🎬 など) や label を付け外しする・意味を確かめる | `references/delegate.md` の「印 (label) と表示」 |
| ブラウザの操作 (Claude in Chrome・`agy` の `/browser`) が要る | `references/chrome.md` |

## 使えないとき

- `HC_TERMINAL_ID` が無い (hc の端末の外): この手順は使えない。別の repo を直す前にユーザーに伝えて進め方を聞く
- `pjp` が無い: dotfiles を新しくしてもらう (Linux は `~/dotfiles/setup --self-update --update`、Windows は `dotfiles --self-update apply`)。
  無理なら進め方をユーザーに聞く
- 今の会話が指揮役から依頼を受けた子 (`pjp mark show` の `pjp.role` が child か、親がいる): 自分の判断では子 (孫) を立てない。別の repo の
  変更が要ると気づいたら、報告に書いて止まる。別の repo を触るよう明示的に頼まれたときだけ立ててよく、報告の「立てた子」に書く

## 任せるか、自分でやるか

- ハブの会話は、いつも任せる (ハブの hook が repo の中への書き込みを止める)
- ハブでない会話 (子など) が明示的に頼まれて別の repo を直す: 今の会話で決めたことを写すだけ (数行の設定・説明の直し、参照先の追従) なら
  自分でやってよい。迷ったら任せる

## 流れ

### 1. 会話の始めに、名前と印を付ける (ハブ)

`pjp mark name '<主題>'` で、この会話の space の名前を替え、この端末に label `pjp.role=hub` を付ける (チケットのある会話は
`'TKT-n <主題>'` で、label `pjp.ticket` も付く)。会話を立て直したら同じ名前で打ち直す。いつ打つか・名前の長さは `pjp-hc-hub` の 1.。

### 2. 子を立てる

方針の案を出す前に `pjp child rules` を読み、依頼を scratchpad のファイルに書き、`pjp child new` で立てる (`references/common.md` の
「起動する」)。

### 3. 報告を受ける・答える

報告は `<hc from="<machine>/t13">子 A: …</hc>` の形で届く。`pjp child read <英字>` で読み、答えはファイルに書いて `pjp child send <英字>
--file <答え>` で送る (`references/common.md` の「待つ・読む」「子の質問と確認の画面」)。

**前の作業の文脈をそのまま引き継がせない (ユーザーの指示)。** 前に作業をした子に別の作業を頼むなら立て直し、同じ流れの次の作業なら残すものを
決めて compact し、同じ作業の続きならそのまま送る (`references/delegate.md` の「前の作業の子に次を頼むか」)。

### 4. 片付ける

PR が merge され、子の報告の「merge の後にすること」を済ませたら `pjp child cleanup <英字>` (`references/common.md` の「片付け」)。
