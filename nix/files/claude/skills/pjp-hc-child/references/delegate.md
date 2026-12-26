# 子の続きと例外 (次を頼む・effort を上げる・止まったとき)

当たった場面の節だけ読む。ふだんの手 (立てる・報告を受ける・答える・片付ける) は `references/common.md`。

## 前の作業の子に次を頼むか (立て直す・compact・続ける)

**ユーザーの指示:** 前の作業で使った子の会話をそのまま使い回して、文脈を引き継がない。前に作業をした子に依頼を送る前 (再起動の後に
`--continue` で立て直した子も) に、毎回次を見る。

- 前の別の作業の文脈が残っているか (`pjp child ls`・立てたときの `note 用:` の行・前の報告の PR・`--continue` で立てたか)
- 文脈の残り: `pjp child read <英字> --lines 0` の status line (`📄top · <model> · <dir> · <branch> · NN% left`)。新しい会話を立てたばかりと
  compact の直後は出ず、次の 1〜2 往復で戻る。`--continue` で立てた直後は、前の会話の値が出る
- 「new task? /clear to save …k tokens」の案内: 前の文脈が大きく、今の依頼が別の作業に見えた

| 頼むこと | 手 |
| --- | --- |
| 別の作業 (別の PR・別の目的) | **立て直す。** 新しい worktree で子を立てる。同じ worktree を使うなら `--fresh`。前の作業から要ること (前の PR・決まったこと・残っていること) は依頼文に書く |
| 同じ流れの次の作業 (前の PR に続く PR など) で、前の文脈の一部が役立つ | **compact してから続ける。** 残すものを親が決める |
| 同じ作業の続き (レビューの直し・rebase・報告への答え・merge の後にすること) | **そのまま続ける。** 残りが 30% 未満なら、先に compact を挟む |

- 迷ったら立て直す (持ち越した文脈は、別の作業の前提を引きずらせ、往復のたびに token を食う)
- 残すものは、次の作業に要るものだけを 1 段落で書く: branch と PR・決まったこと・守ること (チケットの ID も)。次の依頼は compact の後に送る
- 再起動の後の `--continue`: 続きの作業なら使ってよい。立てた直後の残りが 50% 未満なら、依頼の前に compact を挟む
- 長く動かす運用の子 (bot や常駐の処理): 日をまたいだら立て直し、今の状態 (動いているもの・設定・前の日に起きたこと) を依頼文で渡す。
  同じ日でも、ひとまとまりが済んだ区切りで compact する
- 作業が替わり、性能レベルも上げるなら、選んだ手の起動に `--model` と `--effort` を付ける (レベルだけを上げる手は下の「effort を上げる」)

### 打ち方

- 立て直す: 新しい worktree なら `pjp child new` (前の子は PR が merge されたら片付ける)。同じ worktree なら
  `pjp child restart <英字> --fresh --brief <依頼>` (`--continue` なしの新しい会話。cli・model・effort・pack・chrome は引き継ぐ。子のチケットの印
  `pjp.ticket` は引き継がないので、チケットのある子には依頼で `pjp mark name` を打たせる)。止まった・`!!` が出たら、下の「effort を上げる」の
  箇条書きを見る
- 立て直した子の依頼には、「この子は <レベル> …」の行の後ろに「この子は前の作業 (<前の PR か作業の名前>) の会話を続けずに立て直した。前の作業から
  要ることは背景に書いた」と書き、「背景」に前の PR・決まったこと・残っていること・今の状態を書く
- compact してから続ける: 子が idle か done のときに、2 つ続けて打つ (`hc send` の札ごと `/compact` の後ろに入り、command として効く):

  ```text
  hc keys <子の端末> / c o m p a c t space
  pjp child send <英字> --file <残すものを 1 段落で書いたファイル>
  ```

  `pjp child ls` で working でなくなったら、`pjp child read <英字> --lines 20` で「⎿ Compacted」を見てから次の依頼を送る (「Not enough
  messages to compact.」ならそのまま送ってよい)

### 起動済みの子に足す

「入口 `pjp-pack-<pack>` を読み、要る skill を Skill tool で名前を指して呼んで」と送る。会話は止めない (説明つきの一覧は、立て直しても
続きの会話には届かない。どうしても要るときだけ、子の `skillOverrides` を書いて `/compact` させる。会話は要約される)。

## effort を上げる

子の作業が難しくなったら、上げる手と上げる先は指揮役が選ぶ (ユーザーの決まり)。`child-rules.md` の 4 段階性能レベル (`L1` → `L2` → `L3` →
`L4`) と CLI 別 `(model, effort)` 対応表を引き直し、同じ CLI の上位レベルの `--model` と `--effort` を渡す (effort の名前や上限の違いを
理由に別 CLI へ切り替えない)。

| 手 | 向く場面 | 打つもの |
| --- | --- | --- |
| 立て直す (同じ worktree で続きから) | 今の文脈のまま続けさせたい | `pjp child restart <英字> --model <id> --effort <値> --brief <続きの依頼>` |
| 新しい子に引き継がせる | やり方を組み直したい・散らかった文脈を引きずらせたくない | `pjp child new` (依頼に branch・PR・残っていること・詰まった所を書き、前の子の branch と PR を使わせる) |

- `restart` は前の端末を終えて (working なら `--force` が要る)、同じ worktree・名前・英字・space で続きから (`claude`・`agy` は
  `--continue`、`codex` は `resume --last`) 立てる。cli・model・effort・pack・chrome は前の値を引き継ぎ、替えるものだけを渡す
  (`--pack` か `--synced` を 1 つでも渡すと、pack は渡したものだけになる)
- `!! 前の端末 … が立てた端末が N つ生きている` が出たら、その端末の親は消えた端末のまま残り、Agents 欄の木で子の下に出ない。続きの
  依頼に、その端末を閉じさせてから子の端末で `hc run --outlive-parent` で立て直させる (使わせるとき)・閉じさせる (要らないとき) を書く (閉じずに
  立て直すと二重に動く。止めてよいか分からなければユーザーに聞く)。前の端末と一緒に終わる孫がいれば止まる (終わってよければ `--force`)
- 子が解説動画を作っている間は止まる (前の端末を終えると作るのが止まる)。終わるのを待つか、止まっているなら `--force`
- 子のチケットの印は、前の端末が消えていると引き継げない。続きの依頼に「`pjp mark name '<子のチケットの ID> <一言>'` を打ち直す」と書く
- 再起動で終わった子も `pjp child restart <英字>` で続きから立つ。同じ worktree で後から別の会話を立てていて、それより前の会話を続けたい
  ときだけ `--session <会話の ID>` (子のマシンの `~/.claude/projects/<worktree のパスの / と . を - にした名前>/` の `<ID>.jsonl`。
  `hc exec --on <machine> -- ls -t <その絶対パス>` で新しい順に出る)
- 続きの依頼の頭に「この子は <レベル> (model <id>・effort <値>) で立て直した (<理由>)」と書き、上げたことと理由をユーザーへの報告で伝える

## 起動で止まった・`!!` が出たとき

- **確認の画面 (`mise` の trust 確認・worktree の信頼確認など) で止まった・30 秒たっても報告が無い:** 画面を読み、`references/common.md` の
  「起動直後の画面」「答えてよい範囲」に従う
- **`child-rules.md` が未確認か、更新されている:** 何も作らずに全文を出して止まる。読んで方針を見直し、そのまま打ち直す。手元と既定の両方が
  変わったと出たら、差分を見せてどちらを取り込むかをユーザーに聞き、答えが届いてから出たコマンドをそのまま打つ (自分で選ばない。
  `pjp child rules sync --force` は既定を取り込み、手元を `child-rules.md.dotfiles-bak-<日時>` に退避する。`--accept-local` は手元を残す)
- **子のマシンが選べない:** 自動で選ぶのは、空きコア (コア数 - 1 分の負荷) 1・空きメモリ 4 GiB・ディスクの空き 10% 以上で、ハブと同じ
  アカウントの用意がある SSH 先の Linux (`--chrome` の子は WSL だけ)。外したわけは出力の頭に出る (用意の手まで見るなら
  `--on <その machine> --dry-run`)。`--on wsl` は手元の WSL の machine を名前によらず選び、無ければ足し方を出して止まる (`pjp-hc-hub` の
  `references/hub-setup.md` の「子を立てるマシンを足す (hc の machine)」。WSL の中の Linux のハブなら、足さずに `--on local`)
- **既定を替える・確かめる:** `~/.config/pjp/hub.toml` の鍵 (`default_machine`、`[auto]` の order・exclude・last・下限、`[child]` と `[child.claude|agy|codex]`
  の既定の CLI・effort・上限 `max_effort`・model・account。`[child.<cli>]` が `[child]` より先に効く) は `pjp child --help` と、
  `pjp child rules --init` が作るコメントの雛形で見る。ハブの handoff (話題を新しい会話へ切り離す) の既定も、同じファイルの `[handoff]`
  (mode・default_cli・default_account・permission・effort・model) と `[handoff.claude|agy|codex]` (effort・model・permission) に書ける
  (`pjp hub handoff-argv` が読む)
- **子のマシンに CLI・アカウントの用意が無い:** 出た文の手 (下の「アカウント」) をしてから打ち直す。claude が見つからない (core の PATH に
  無い) なら、子のマシンの素の対話シェルで `hc server restart --fresh` を打つようユーザーに頼む。`agy` は、子のマシンに入っていてログイン済み
  (か `GEMINI_API_KEY`・`AGY_ADC_AUTH`) の所だけを使う。無ければ、案内のとおり `--on local` か `hub.toml` の `[auto] order` の `"local"` にする
- **worktree を切れない:** 子のマシンで `gh auth status` を確かめる。急ぐなら、worktree を手で切って `--dir` で立てる (片付けは
  `cleanup --repo <owner/repo> --branch <作業の branch>`)
- **依頼が 30,000 字を超えた:** まず短くする。分けるなら、前半の最後に「続きを送るまで待つ」と書いて立て、子が idle になってから後半を
  `pjp child send --file` で送る
- **space の行の `!!`** (herdr-app の無いマシン・Linux のハブ): label は付いているので、herdr-app を開けば出る。`note: herdr-app の版が
  space.new の focus を知らない` が出たら、ユーザーの画面が子の space へ移っている
- **親を取り違えた:** その子を `hc kill`・`hc rm` で終えて立て直す

### アカウント

ハブの `CLAUDE_CONFIG_DIR` が空か `~/.claude` なら素の claude、`~/.claude-<名前>` なら `claude-<名前>` で立つ。それ以外 (家の外など) なら
何も打たずに止まるので `--account <名前>|default` で渡す。ほかのアカウントのハブは、herdr-app で worktree を切った後に、その端末で
`claude-work` などを手で打って起こす (ユーザーの決まり)。

- `--dry-run` と立てたときの出力の `アカウント:` の行に、選んだアカウントとわけが出る。用意が無ければ worktree を作る前に止まる (素の claude に
  黙って落とさない)
- 止まったら、出た文のとおりユーザーに用意してもらう (ハブからはしない): 子のマシンの `claude-account check <名前>` が出す手、
  claude-account の無いマシンでは `claude-<名前>` を起こして `/login` するか案内どおりに token を置く。`claude-<名前>` があるのに core の PATH に
  無いなら、子のマシンの素の対話シェルで `hc server restart --fresh` を打ってもらう。素の claude の用意も `claude-account check default` で
  確かめる。急ぐなら `--account default` か、用意のできた名前で立てる
- `restart` は立てたときのアカウントで起こす (替えるなら `--account`)。`pjp child ls` は、名前のアカウントの子の行末に出す
- ログイン以外 (settings・skill・会話の記録) は `~/.claude` と共有。信頼の確認の記録はアカウントごとなので、新しい worktree で信頼の確認が
  出ることがある (承認してよい)。token のアカウントの子は、claude.ai の connector と Remote Control を使えない

## 依頼を送る (起動の後)

`pjp child send <英字> --file <ファイル>` が止まったときの手。`--force` は使わない。

- 子の端末で Claude が動いていないと、送らずに終了コード 1 で止まる (hc が端末の中身を shell に替えていて、文を 1 行ずつコマンドとして
  打つため)。`pjp child read <英字> --lines 0` で画面を見て、shell なら `pjp child restart <英字>` で立て直してから送る (前の作業の文脈を
  持ち越さないなら `--fresh --brief`)。その端末に `claude --resume …` などを打たない。わざと shell に送るときだけ `--no-agent-check`
- 送った文が子の入力欄に残ると、道具が Enter だけを入れ直す (「Enter を N 回入れ直した」)。2 回入れ直しても残って止まったら、**送り直さず**
  (入力欄で二重になる)、画面を見て `hc keys <子の端末> enter`
- 子が確認の画面で止まっていれば断られる (`references/common.md` の「子の質問と確認の画面」)
- `started: 不明` は、状態を報告しない相手。届いたかを `pjp child read` の画面で見る

## 片付けが止まったとき

`pjp child cleanup <英字>` は、理由の文を出して止まる。

- PR の無い子: `--no-pr`。作業の branch が見つからない: `--branch <作業の branch>`。`--checkout`・`--dir` で立てた子が PR を出した:
  `--repo <owner/repo> --branch <作業の branch>` (worktree と branch は消さない)
- 孫が生きている: 先に子に片付けさせる (依頼に、孫を片付けるのは「この worktree の外を触る」の例外で、子自身は片付けないと書く)
- 子が解説動画を作っている: 待つか、止まっていれば子に `pjp mark video stop` を打たせる。見ていない動画の印は、この会話の端末へ移る
- 働いている子を止めてよい・ほかを確かめたうえで進めるときだけ `--force` (動画の印と、space に残ったユーザーの端末の扱いは出た行のとおり)
- 消せなかった branch は残る (`pjp-git-worktree-cleanup` が一覧にあれば、それで片付ける)

## 子の英字が合わないとき (ハブを立て直した・ほかの会話の子)

- ハブの会話を立て直した (Windows の再起動の後など) 新しい端末には `pjp.ticket` が無い。チケットのある会話は、同じチケットで
  `pjp mark name` を打ち直してから `pjp child …` を打つ (打たないと空の控えを見る)。チケットの無い会話は `--ticket t-<前の端末の住所>` を付ける
  (住所は控えのファイル `~/.local/state/pjp/children/<親のチケット>.tsv` の名前で分かる)
- ほかの会話の子を扱う・親の会話が先に終わった子をユーザーに頼まれて片付けるときは、`--ticket <親のチケット>` (チケットの無い親なら
  `t-<親の端末の住所>`)

## 子のマシンで GitHub へ出る git

手で `hc exec`・`hc run --on` から GitHub へ出る git を打つときは、gh の資格情報 (HTTPS) を付ける (素の git は SSH に出て 1Password の
承認の窓を出す): `git -C <checkout> gh fetch origin`。`git gh` の無いマシン (Windows の `--on local` など) では次の組を付ける。`ghq get` の
ように中で git を呼ぶものには、同じ組を `GIT_CONFIG_COUNT`・`GIT_CONFIG_KEY_<n>`・`GIT_CONFIG_VALUE_<n>` の env (`hc exec --env`) で渡す

```text
git -c credential.https://github.com.helper= -c 'credential.https://github.com.helper=!gh auth git-credential' -c url.https://github.com/.insteadOf=git@github.com: -c url.https://github.com/.insteadOf=ssh://git@github.com/ -C <checkout> fetch origin
```

## 自分でやるときの決まり

子を立てずに、今の会話で別の repo を直してよいとき (SKILL.md の「任せるか、自分でやるか」) の決まり:

- `git -C <checkout> fetch origin` の後に `git -C <checkout> worktree add -b <prefix>/<名前> ~/.herdr/worktrees/<repo>/<名前>
  origin/<既定の branch>` で切り、`git -C <worktree> branch --unset-upstream` で追跡先を外す (prefix は feat・fix・docs・chore)
- 先にその repo の CLAUDE.md・AGENTS.md・README を読む (今の会話には読み込まれていない)
- ファイルは絶対パスで直し、git は `git -C <worktree>`、`gh` やその repo の script は `(cd <worktree> && …)` で打つ (素の
  `cd` で移らない。Bash の cwd は呼び出しをまたいで残る)
- 方針の承認はユーザーの CLAUDE.md の決まりに従う (直す中身と PR までを言い切った指示は承認とみなす)
- public な repo の branch・commit・PR に、今の会話の repo の名前・社内の事情・private な repo の PR の URL や commit の SHA を書かない。
  ほかの repo の issue・PR・commit への参照は、PR の本文とコメントでは backquote で囲み、PR のタイトルと commit の message には書かない。
  PR を出した後に branch を改名しない
- push は `git -C <worktree> push -u origin HEAD`。反映は merge の後と報告に添える。merge の後にすること (その repo の CLAUDE.md・README・
  skill・docs で探す) のうち、worktree でできるものは merge の後・片付けの前に自分でし、ユーザーが手元の checkout で打つもの (pull・setup など)
  は報告で伝える
- チケットへの PR の結び方は、足し分 (`pjp-hc-child-private`) の手

## 印 (label) と表示

| label | 値 | 付ける・外すもの |
| --- | --- | --- |
| `pjp.role` | `hub`・`child` | `pjp mark name`・`pjp child new` |
| `pjp.ticket` | チケットの ID | `pjp mark name 'TKT-n …'` |
| `pjp.letter` | 子の英字 | `pjp child new` |
| `pjp.asking` | 問いの要旨 | `pjp mark asking` が付け、ユーザーの発言が届くとハブの hook が外す (手で外すなら `pjp mark answered`。`pjp-hc-hub` の 1.) |
| `pjp.mq` | `pjp mq` のキュー状態 (JSON: `state`・`count`・`text`) | `pjp mq` が未完了依頼・占有札・未読の要対応がある端末に付け、ゼロになったら外す (`🚦`・`🚀`・`⚠️`) |
| `pjp.finished` | 済んだ日時 | `pjp mark finished`・`unfinished` (worktree の会話だけ。チケットを閉じても付く) |
| `pjp.panel`・`pjp.panel.nudged` | panel の正本のパス・知らせた hook | `pjp hub panel open`・`push` と hook |
| `pjp.video.<日時>` | 解説動画 (名前・`making`/`done`) | `pjp mark video start`・`done`・`stop`・`watched` (足し分の動画の手) |

- 会話のいる space の行の 2 行目に、mod pjp-spaces が端末の address と印を出す: `❓` ユーザーの答えか対応を待つ (確認の画面とエラーも)・
  `🌱` 親がいる・`🌳[N]` 子が N 人・`🔄` 子か孫が動いている・`👀` 裏の作業 (subagent か手伝いの端末。裏の Bash では出ない) が動いている・
  `🗑️` 済んで子が 0 人で止まっている (`❓`・`👀`・作っている解説動画が無いとき)・`↑ <親の名札>`。3 行目から解説動画の行 (`🎬⏳:<名前>`
  作っている・`🎬✅:<名前>` まだ見ていない)。細部は `pjp-hc-hub` の `references/spaces.md`。pjp-spaces の無い herdr-app では Agents 欄の木で見る
- 印は `pjp mark show [<端末>]` で確かめる。子は親に聞くので `asking` を打たない

## 罠

| 罠 | 対処 |
| --- | --- |
| 人の書きかけ | ハブの入力欄に書きかけがあると、子の報告は最長 60 秒待ち、書きかけに混ざりうる。子の報告は 1 行にさせ、中身は画面で読む |
| `hc run` を手で打つ | `--parent` を渡さない (この会話の子にならない。`HC_TERMINAL_ID` の端末が親になる) |
| Remote Control | 子は付けずに立つが、`/config` の「Enable Remote Control for all sessions」が on だと有効になる。そうと分かったら、子をどう立てるかをユーザーに聞く |
| `agy`・`codex` の子 | `agy` は `--dangerously-skip-permissions` で立つので、ほかのディレクトリも絶対パスで触れる。再開は `--continue` か `--resume <id>` |

<!-- dotfiles-ref.LINT.IfChange(agy-codex-effort-clamp) -->
- `agy`・`codex` の子に `--effort max` を渡すと、どちらも `xhigh` に丸めて `note:` を出す
<!-- dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-child/src/child/new.rs:agy-codex-effort-clamp) -->
