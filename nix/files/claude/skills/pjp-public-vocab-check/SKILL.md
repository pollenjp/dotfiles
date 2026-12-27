---
name: pjp-public-vocab-check
description: >-
  public な repo (GitHub・GitLab) へ出すもの (push する commit・PR や issue の文・release の notes と asset・gh api で書く値) に、業務や
  private の語・画像が混ざっていないかを確かめる。hook public-vocab-guard が、印の無いものや禁止語の一覧の語が入ったものを止めたとき、
  private な repo の commit を public へ写す前・merge の前、public 語彙の検査・印 (check・mark) と言われたときに読む
---

# pjp-public-vocab-check

public な repo に一度出した語と画像は、force push しても古い commit の SHA と本文の編集の履歴から引ける。出す前に 2 段で確かめ、
通ったものに印を付ける。hook (public-vocab-guard) は、出すものがどれも印にあれば通す。

| 段 | 何をするか | いつ |
| --- | --- | --- |
| 1 段目 | 禁止語の一覧と、文字のまま突き合わせる | 毎回 (hook も CLI も流す) |
| 2 段目 | subagent が差分・commit の message・画像・本文を読み、業務や private から来たと思える語・画像を探す | 印の無いものがあれば毎回 |

hook に止められたら、検査するかを聞かずに、下の手順を 2 段目まで流す。飛ばすのは、ユーザーが今回はしないと言ったとき (指揮役から
任された子の会話なら、指揮役からそう届いたとき) だけ。そのときは検査せず、hook の文のとおり skip を付けて打ち直す。

## CLI

1 段目と印は hook の CLI で扱う (hook と同じ実装)。

| OS | 呼び方 |
| --- | --- |
<!-- @agent: claude -->
| Linux・WSL・macOS | `bash ~/.claude/hooks/public-vocab-guard.sh check\|mark …` |
| Windows の Bash tool (Git Bash) | `"$USERPROFILE/.claude/hooks/dotfiles-claude.exe" public-vocab check\|mark …` |
| Windows (PowerShell) | `& "$env:USERPROFILE\.claude\hooks\dotfiles-claude.exe" public-vocab check\|mark …` |
<!-- @elif-agent: agy -->
| Linux・WSL・macOS | `bash ~/.gemini/antigravity-cli/hooks/public-vocab-guard.sh check\|mark …` |
| Windows (PowerShell) | `& "$env:USERPROFILE\.gemini\config\hooks\dotfiles-agy.exe" public-vocab check\|mark …` |
<!-- @elif-agent: codex -->
| Linux・WSL・macOS | `bash ~/.codex/hooks/public-vocab-guard.sh check\|mark …` |
| Windows (PowerShell) | `& "$env:USERPROFILE\.codex\hooks\dotfiles-codex.exe" public-vocab check\|mark …` |
<!-- @end -->
<!-- @agent: agy codex -->

Windows では、下の手順の `bash "$g" check|mark …` を、上の exe の `public-vocab check|mark …` に読み替える。
<!-- @end -->

```text
check|mark [--dir <repo>] [--text <文>]… [--text-file <f>]… [--file <f>]… [<rev>…]
```

- `<rev>…` は `git rev-list` に渡す (`--no-walk <40 桁>…` もよい)。何も渡さなければ、今の branch の push 先の remote の追跡 ref から
  辿れない commit (`HEAD --not --remotes=<push 先>`。HEAD をその remote へ押すときに hook が見る commit を全部含む)
- `--text` は短い文 (タイトルなど)、`--text-file` は本文のファイル (末尾の改行・CRLF は鍵に入らない)、`--file` は release の asset・
  `gh api --input` のファイル (バイトのまま)
<!-- dotfiles-ref.LINT.IfChange(cli-output) -->
- `check` の出力: 使った一覧 (`一覧: <path>` か `一覧: なし (探した所: …)`) → 1 段目 (`1 段目: 当たりなし`・`1 段目: 当たり N 件` と
  `- <場所> (一覧の N 行目)` の行・`1 段目: 飛ばした`) → `印 (<path>):` → 項目ごとの `済|未 commit <40 桁> <件名>`・
  `済|未 text <鍵> <名前>`・`済|未 file <鍵> <名前>`。場所と名前は `--text の N 個目` のように引数の順で書く。当たりがあれば終了
  コード 1 で、commit の件名を出さない。当たりが無ければ、`未` があっても 0
- 印の無い commit の 40 桁を取り出す: `bash "$g" check "${items[@]}" "${revs[@]}" | awk '$1 == "未" && $2 == "commit" { print $3 }'`
<!-- dotfiles-ref.LINT.ThenChange(nix/files/claude/hooks/public-vocab-guard.sh:cli-output) -->
- `mark`: 1 段目に当たりがあれば付けない (終了コード 1)。印は `~/.local/state/pjp-public-vocab/marks` (repo の外)

## 手順

1. **出すものを決める。** hook の止めた文の項目 (commit・タイトル・本文・asset・フィールド) が、確かめるものの全部 (「いつも聞く」の
   項目は印を付けられない。hook の文のとおり聞く)。続けて出すもの (PR のタイトルと本文・レビューへの返事など) も先に書き、一緒に
   確かめる (別々だと、そのたびに 2 段目が要る)。rebase・amend も先に済ませる。本文はファイルに書いて `--body-file` で出す (印は
   ファイルの中身で付く。`--body "$(cat f)"` でも同じ鍵。`$(printf …)`・変数・`$'…'` で組み立てた文は hook が解けず、印も合わない)
2. **1 段目を流す。** 出すものを全部 1 回の引数に並べる。例: PR を出す前の push (押す先は origin) と PR の文 (`<scratchpad>` は
   自分の一時置き場)

<!-- @agent: claude -->
   ```bash
   g=~/.claude/hooks/public-vocab-guard.sh
   items=(--text 'feat: …' --text-file <scratchpad>/pr-body.md)
   revs=(HEAD --not --remotes=origin)   # 文があるときは commit の rev も書く
   bash "$g" check "${items[@]}" "${revs[@]}"
   ```
<!-- @elif-agent: agy -->
   ```bash
   g=~/.gemini/antigravity-cli/hooks/public-vocab-guard.sh
   items=(--text 'feat: …' --text-file <scratchpad>/pr-body.md)
   revs=(HEAD --not --remotes=origin)   # 文があるときは commit の rev も書く
   bash "$g" check "${items[@]}" "${revs[@]}"
   ```
<!-- @elif-agent: codex -->
   ```bash
   g=~/.codex/hooks/public-vocab-guard.sh
   items=(--text 'feat: …' --text-file <scratchpad>/pr-body.md)
   revs=(HEAD --not --remotes=origin)   # 文があるときは commit の rev も書く
   bash "$g" check "${items[@]}" "${revs[@]}"
   ```
<!-- @end -->

   文や `--file` だけを渡すと、commit は見ない。fork に押すなら、public な upstream の追跡 ref も外してよい
   (`HEAD --not --remotes=origin --remotes=upstream`)。当たりがあれば、場所を開いて語を一般的な語・架空の語に替え (commit なら書き直す。
   指揮役から任された子の会話なら、替える前に指揮役に聞く)、1 段目から流し直す。当たった語を、返答・commit・PR・チケットに書き写さない
3. **2 段目の材料をそろえる。** `check` の `未` の行だけが対象 (`済` は前に確かめた)。その commit が画像を足した・変えたかも見る:

   ```bash
   todo=$(bash "$g" check "${items[@]}" "${revs[@]}" | awk '$1 == "未" && $2 == "commit" { print $3 }')
   for sha in ${todo}; do git show --name-only --diff-filter=AMR --format= "${sha}"; done \
     | grep -iE '\.(png|jpe?g|gif|webp|svg|bmp|ico|tiff?|avif|heic|heif|pdf)"?$' || true   # 何も出なければ画像は無い
   ```

   画像が 1 つでも出たら、`references/images.md` を読んで全部を取り出し、下の依頼の「画像」に並べる。PR の本文が画像を載せるなら、
   載せる前の手元のファイルも並べる (URL の先の画像は subagent から見えない)
<!-- @agent: claude -->
4. **subagent に確かめさせる。** Agent tool で `subagent_type: general-purpose`・`model: sonnet`・`effort: high` (見落としの損が大きい)。
   対象は 1 回の呼び出しにまとめる。依頼はこの形 (`<…>` を埋める):
<!-- @else -->
4. **subagent に確かめさせる。** subagent を 1 つ立てる (見落としの損が大きいので、model や推論の量を選べるなら軽くしすぎない。
   立てられないときは、自分で下の依頼のとおりに読む)。対象は 1 回の呼び出しにまとめる。依頼はこの形 (`<…>` を埋める):
<!-- @end -->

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
   見てよい (基の ref が無ければ見ない。出ているものは、業務の語のときだけ挙げる)。
   答えの形: 見つけたものごとに「| 場所 | 語・写っているもの | なぜ怪しいか | 確からしさ (高・中・低) |」の表の行。読めなかったもの
   (開けない画像・長すぎて読み切れない差分) は「読めなかった: <場所>」の行。どちらも無ければ「見つからなかった」の 1 行だけ。
   ```

5. **結果を読む。**
   - 「見つからなかった」→ 確かめたものだけに印を付ける (`未` が無ければ打たない)。commit は rev の範囲でなく、2 段目に渡した 40 桁を
     渡す (範囲だと、check の後に積んだ commit にも印が付く)。付いたかは `check` の流し直しで見る (全部 `済` になる)

     ```bash
     # 変数は、前に打ったコマンドから残らない。g・items も書き直す (何も渡さないと、確かめていない commit にも印が付く)
     bash "$g" mark "${items[@]}" --no-walk <2 段目に渡した 40 桁>…   # commit が無ければ --no-walk から後ろは書かない
     ```

   - 「読めなかった」がある → その所を自分で読むか、subagent に分けて渡し直す。読み終えるまで印を付けない。読めないままのもの
     (実行ファイルなど) は、見つかったときと同じく聞く
   - 見つかった → 表をユーザー (指揮役から任された子の会話なら、聞く文を書いて止まり、指揮役) に見せ、直すか出してよいかを聞く。
     出してよいと言われたら、上と同じ形で `mark` を打つ。直したら 1. から流し直す
6. **止められたコマンドを、そのまま打ち直す。** また止められたら、hook の文の鍵・SHA を `check` の出力と比べる。違うもの (検査の後に
   直した本文・範囲に無かった commit) は、その分だけ 2 段目を流す。同じなのに止まるなら、検査し直さずにわけ (hook が解けない文 (1.)・
   読み書きできない印のファイル) を直す

## merge の前に呼ぶ (private な repo の commit を public へ写す形)

private な repo で積んだ commit を、merge のあとに public な repo へ写すときは、merge の前に範囲を渡して同じ手順を流す
(`check origin/main..HEAD` → 2 段目 → `mark --no-walk <確かめた 40 桁>…`)。写した commit の SHA が同じなら、hook は印を見て通す。

## 気をつけること

- 印は「確かめた」の印。2 段目を流していないのに `mark` を打たない。hook が解けない字のままの文 (`$BODY` など) にも付けない (次から、
  中身を見ずに通る)
- 確かめは push のたびに要り、rebase・amend で SHA が変わった commit も確かめ直しになる。push は PR を出すとき (と直しを出すとき) に
  まとめる
- push・gh・glab は、commit を作る・branch や HEAD を動かす・本文や asset のファイルを書き換えるコマンドの後に、分けて打つ (並べると
  hook が中身を確かめられずに止め、`PJP_PUBLIC_VOCAB=skip` でも通さない)
- 一覧が無いマシンでは 1 段目は飛ぶ (`check` の頭が `一覧: なし`)。一覧は dotfiles-private の `public-vocab/deny.txt` (1 行 1 語。空行と `#` で始まる行は
  飛ばす)
- hook が見ないもの: `gh api graphql` の mutation・`glab api`・`glab release`・`git subtree push`・annotated tag の message・git の
  notes・ブラウザで上げる画像 (Windows では PowerShell の `Start-Process` で起こした git も)。これらで public へ出すときは、この手順で
  確かめてから打つ
