---
name: pjp-public-vocab-check
description: >-
  public な repo (GitHub・GitLab) へ出すもの (push する commit・PR や issue のタイトルと本文・release の notes と asset・gh api で書く値)
  に、業務や private の語・画像が混ざっていないかを確かめるときに使う。hook public-vocab-guard が「[public-vocab-guard] … 印が無い」で
  止め、ユーザー (か指揮役) が今回の検査をすると答えたとき、「[public-vocab-guard] … 禁止語の一覧の語が入っている」で止めたとき、
  private な repo で作った commit を public へ写す前・merge の前に確かめるとき、public 語彙の検査・印 (check・mark) と言われたときに読む
metadata:
  pjp-targets: claude
---

# pjp-public-vocab-check

public な repo に一度出した語と画像は、force push で branch から外しても、古い commit は SHA で、本文の古い版は編集の履歴で引ける
(消しきれない)。出す前に 2 段で確かめ、通ったものに印を付ける。hook (`~/.claude/hooks/public-vocab-guard.sh`) は、出すものが
どれも印にあれば通す。

| 段 | 何をするか | いつ |
| --- | --- | --- |
| 1 段目 | private な禁止語の一覧と、文字のまま突き合わせる (AI を使わない) | 毎回 (hook も CLI も流す) |
| 2 段目 | subagent が差分・commit の message・画像・本文を読み、業務や private から来たと思える語・画像を探す | ユーザー (か指揮役) が今回するとき |

検査するかを決めるのはユーザー。hook に止められて、まだ聞いていなければ、先に聞く (指揮役から任された子の会話なら、聞く文を書いて
止まり、指揮役に知らせる)。しないと言われたら、この skill は使わず、hook の文のとおり `PJP_PUBLIC_VOCAB=skip` を付けて打ち直す。

## CLI

1 段目と印は hook のファイルの CLI で扱う (hook と同じ実装なので、ここで通れば hook も通る)。

| OS | 呼び方 |
| --- | --- |
| Linux・WSL・macOS | `bash ~/.claude/hooks/public-vocab-guard.sh check\|mark …` |
| Windows (PowerShell) | `& "$env:USERPROFILE\.claude\hooks\dotfiles-claude.exe" public-vocab check\|mark …` |

```text
check|mark [--dir <repo>] [--text <文>]… [--text-file <f>]… [--file <f>]… [<rev>…]
```

- `<rev>…` は `git rev-list` に渡す。何も渡さなければ `HEAD --not --remotes` (push で押す commit と同じ)
- `--text` はタイトルなどの短い文、`--text-file` は本文のファイル (末尾の改行・CRLF は鍵に入らない)、`--file` は release の asset・
  `gh api --input` のファイル (バイトのまま)
<!-- dotfiles-ref.LINT.IfChange(cli-output) -->
- `check` の出力: 使った一覧 (`一覧: <path>` か `一覧: なし (探した所: …)`) → 1 段目 (`1 段目: 当たりなし`・`1 段目: 当たり N 件` と
  `- <場所> (一覧の N 行目)` の行・`1 段目: 飛ばした`) → 項目ごとの `済|未 commit <40 桁> <件名>`・`済|未 text <鍵> <名前>`・
  `済|未 file <鍵> <名前>`。当たりがあれば終了コード 1
- 印の無い commit の 40 桁を取り出す: `bash "$g" check "${args[@]}" | awk '$1 == "未" && $2 == "commit" { print $3 }'`
<!-- dotfiles-ref.LINT.ThenChange(nix/files/claude/hooks/public-vocab-guard.sh:cli-output) -->
- `mark`: 1 段目に当たりがあれば付けない (終了コード 1)。印は `~/.local/state/pjp-public-vocab/marks` (repo の外。push されない)

## 手順

1. **出すものを決める。** hook の止めた文の項目 (commit・タイトル・本文・asset・フィールド) が、確かめるものの全部。本文は
   ファイルに書いて `--body-file` で出す形にする (印はファイルの中身で付く。`--body "$(cat f)"` で出しても同じ鍵)
2. **1 段目を流す。** 出すものを全部 1 回の引数に並べる (この引数を 5. の `mark` にもそのまま渡す)。例: PR を出す前の push と PR の文

   ```bash
   g=~/.claude/hooks/public-vocab-guard.sh
   args=(--text 'feat: …' --text-file <scratchpad>/pr-body.md HEAD --not --remotes)   # 文があるときは commit の rev も書く
   bash "$g" check "${args[@]}"
   ```

   文や `--file` だけを渡すと、commit は見ない (rev を何も渡さないときだけ `HEAD --not --remotes` になる)。当たりがあれば、場所を開いて
   語を一般的な語・架空の語に替える (commit なら書き直す)。当たった語を、返答・commit・PR・チケットに書き写さない。直したら 1 段目から
   流し直す
3. **2 段目の材料をそろえる。** `check` の `未` の行だけが対象 (`済` は前に確かめた。取り出し方は上の「CLI」)。足した・変えた画像は
   取り出して見せる:

   ```bash
   todo=$(bash "$g" check "${args[@]}" | awk '$1 == "未" && $2 == "commit" { print $3 }')
   out=$(mktemp -d)   # Claude Code なら scratchpad の下でよい
   for sha in ${todo}; do
     git show --name-only --diff-filter=AMR --format= "$sha" \
       | grep -iE '\.(png|jpe?g|gif|webp|svg|bmp|ico|pdf)$' \
       | while IFS= read -r p; do git show "$sha:$p" >"$out/${sha:0:7}-${p//\//_}"; done
   done
   ```

   PowerShell の tool では、取り出す先を scratchpad の下に作り、バイトを崩さないよう `cmd /c "git show <sha>:<path> > <out>\<名前>"` で
   取り出す。PR の本文が画像を載せるなら、載せる前の手元のファイルも足す (URL の先の画像は subagent から見えない)
4. **subagent に確かめさせる。** Agent tool で `subagent_type: general-purpose`・`model: sonnet`・`effort: high` (差分と画像を読んで
   固有の語を拾う仕事で、見落としの損が大きい)。対象は 1 回の呼び出しにまとめる。依頼はこの形 (`<…>` を埋める):

   ```text
   public な repo <owner/repo> へ出す前の確かめ。読むだけで、ファイルを書き換えない・git の状態を変えない・push しない・ネットに出ない。
   対象:
   - commit (repo <repo のパス>): <40 桁>… — `git -C <repo のパス> log -p --stat --no-walk=unsorted <40 桁>…` で差分と message を読む
   - 画像: <取り出した画像のパス>… — Read で見る (写っている字も読む。svg は中の文字を読む)
   - 文: <本文のファイル>…、タイトル「<タイトル>」
   探すもの: ユーザーの業務・顧客・取引先・社内・private な repo や人から来たと思える固有の語と画像。会社・組織・製品・案件の名前、
   人の名前、社内の host 名・domain・IP・URL (Notion・Slack・Jira・Backlog など)、クラウドのアカウント ID、private な repo の名前、
   業務の画面・構成図のスクショ。試験の見本や fixture の語が、一般的な架空の語 (example.com・Acme・foo) でないもの。
   語が public な既存の部分に出てくるかは `git -C <repo のパス> grep -n -i -F '<語>' <public な基の ref (origin/main など)> --` で
   見てよい (基の ref が無ければ見ない。出ていても、業務の語なら挙げる)。
   答えの形: 見つけたものごとに「| 場所 | 語・写っているもの | なぜ怪しいか | 確からしさ (高・中・低) |」の表の行。無ければ
   「見つからなかった」の 1 行だけ。
   ```

5. **結果を読む。**
   - 「見つからなかった」→ 印を付ける (`bash "$g" mark "${args[@]}"`。`check` を流し直すと全部 `済` になる)
   - 見つかった → 表をユーザー (指揮役から任された子の会話なら、聞く文を書いて止まり、指揮役) に見せ、直すか出してよいかを聞く。
     出してよいと言われたら `mark`。直したら 1. から流し直す
6. **止められたコマンドを、そのまま打ち直す。**

## merge の前に呼ぶ (private な repo の commit を public へ写す形)

private な repo で積んだ commit を、merge のあとに public な repo へ写すときは、merge の前に範囲を渡して同じ手順を流す
(`check origin/main..HEAD` → 2 段目 → `mark origin/main..HEAD`)。写した commit の SHA が同じなら、public への push で hook が印を見て通す。

## 気をつけること

- 印は「確かめた」の印。2 段目を流していないのに `mark` を打たない (しないと決まったときは `PJP_PUBLIC_VOCAB=skip`)
- rebase・amend で SHA が変わった commit は、印が無いので確かめ直しになる。push は commit を積み終えてからまとめて 1 回にする
- 一覧が無いマシンでは 1 段目は飛ぶ (`check` の頭が `一覧: なし`)。一覧は dotfiles-private の `public-vocab/deny.txt` (1 行 1 語。
  空行と `#` で始まる行は飛ばす)
- hook が見ないもの: `gh api graphql` の mutation・`glab api`・`glab release`・annotated tag の message・git の notes・ブラウザで
  上げる画像。これらで public へ出すときは、この手順で確かめてから打つ
