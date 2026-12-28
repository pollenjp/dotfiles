#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の hook と、その検査の CLI。public な repo へ、業務や private の語・画像が混ざっていないかを確かめていないものを出す
# git push・gh pr create などを、打つ前に止める (public 語彙の関門)。
#
# public な repo の commit・PR の本文・画像に入った語は、force push で branch から外しても、古い commit と画像は SHA で、本文の古い版は
# 編集の履歴で引ける (消しきれない)。出す前に 2 段で確かめる。
#
#   1 段目 (毎回・AI を使わない): private な禁止語の一覧 (下の「禁止語の一覧」) に当たる語が無いか
#   2 段目 (既定で流す・AI): skill pjp-public-vocab-check が subagent に差分・commit の message・画像・本文を見せ、確かめたものに印を付ける
#
# 止めた文は、1 段目の当たりなら場所 (語そのものは書かない。会話のログに残すと広がる) と直し方を、2 段目の印が無ければ、聞かずに検査を流し、
# 印を付けて打ち直すよう返す (permissionDecision の deny)。2 段目でユーザー (指揮役から任された子の会話なら指揮役) に聞かせるのは、怪しい
# ものが見つかったときと、印を付けられない操作 (下の「いつも聞く」) だけ。検査を飛ばすのは、ユーザーがそう言ったときだけ (下の「通す口」)。
#
# ## 止めるもの (PreToolUse・matcher Bash)
#
#   git push (git -C … push・git gh push・包むコマンドの中も)
#       押す commit (押す ref から辿れるもの。押す ref の決め方は xref-guard.sh と同じで、refspec の :・push.default=matching は branch を
#       全部、push の URL が複数ならどれも見る)。押す先の remote の追跡 ref から辿れる commit と、公開範囲が public と分かったほかの
#       remote (fork の upstream など) の追跡 ref から辿れる commit は数えない (private な remote にあるだけの commit は数える)。
#       1000 個まで。削除・--dry-run・--help・手元の path への push は見ない
#   gh pr create (new)・edit・comment・review・merge・close・reopen、gh issue create (new)・edit・comment・close・reopen
#       タイトル・本文・コメント (-t・-b・-c・-F・--body-file・stdin。読み方は xref-guard.sh と同じ)・merge の件名と本文
#   gh release create・edit・upload: タイトル・notes・asset のファイル (#label の後ろは外す) と、その名前 (1 段目だけ)
#   gh api (REST) の POST・PUT・PATCH で repos/<owner>/<repo>/… へ書くもの: -f・-F の値 (@file はファイル)・--input のファイル。
#       repos/<owner>/<repo> を visibility=public・private=false にする書き込み (いつも聞く) と、user/repos・orgs/<org>/repos に
#       private を渡さずに repo を作る書き込み
#   gh repo create --public (--public=true も): 説明・--template (いつも聞く) と、--push なら source の dir の押す commit
#   gh repo edit --visibility public (印を付けられないので、いつも聞く)・-d の説明
#   glab mr create (new)・update・note・comment・merge、glab issue create (new)・update・note・comment: タイトル・説明・コメント
#       (-m は note・comment と merge のときだけ本文。-m が無い note は stdin)・merge の message・--attach のファイル。
#       glab mr create --push は dir の押す commit
#   読む長さ (64 KB。gawk・mawk の無いマシンでは 16 KB) を超えたコマンドで、push か gh・glab の出すコマンドの字があるもの
#
# 同じコマンドの前の方に、読むだけと分かっているコマンド (下の simple の終わりの表・git status・fetch・add・push など) のほかがあれば
# (git commit・switch・reset・merge・branch -f・remote set-url・sed -i・cp・build の script など)、後ろの push の押す commit と、gh・glab
# の読む本文のファイルや asset は、hook が走る時点では決まっていないので確かめられないものとして止め、allow でだけ通す (skip では
# 通さない。1 段目を流せない)。remote の名前 (同じコマンドで足すまだ無い名前も) への push は、github.com・GitLab の URL に解けなくても、
# 押す先が決まらないものとして止める。cat > f <<EOF・echo … > f・tee で書いたファイルは、書いた中身を読む。
#
# 行き先の公開範囲: github.com (ssh.github.com も) は gh repo view で引く (10 秒で切る。控えは持たない)。GitLab (host の名前に gitlab を
# 含む) は、資格情報を付けない curl で https://<host>/api/v4/projects/<path を URL encode> を引き、200 なら public、401・404 なら
# public でない (403 は前に置いた CDN などが断ることがあるので、引けないものとして扱う)。ssh の形の URL の host は ssh -G で別名を解く
# (github.com・ssh.github.com・gitlab.com のほか)。ほかの host は見ない。private・internal は通し、public と、公開範囲を引けない
# (gh・curl が無い・未ログイン・時間切れ) ものは止める。出すものを先に数え (手元の git だけ)、無ければ公開範囲を引かない。
#
# ## 禁止語の一覧 (1 段目)
#
# PJP_PUBLIC_VOCAB_DENY (ファイルのパス。渡したら、無くてもほかを探さない) → $DOTFILES_PRIVATE_DIR/public-vocab/deny.txt →
# $(ghq root)/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt (ghq があるとき) → ~/ghq/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt
# の最初にあるもの。1 行 1 語 (頭の BOM・前後の空白・タブは外す。空行と # で始まる行は飛ばす)。語は文字のまま突き合わせ、ASCII の大文字小文字は
# 区別しない。語の端が ASCII の英数字か _ なら、その外側に英数字・_ が続く所には当てない (日本語の語は文の中でも当たる)。見るのは commit
# の message・差分の足した行・足した・名前を変えたファイルの名前・文の全部の行・ファイルの頭の 8 MB (NUL を除く)。消した行・文脈の行・
# merge の commit の差分は見ない。ファイルの名前に当たったら、そのファイルの場所はパスでなく「N 個目のファイル」と書く。一覧が無ければ
# 1 段目を飛ばし、止めるときの文で知らせる (止めない)。
#
# ## 印 (2 段目)
#
# ${XDG_STATE_HOME:-~/.local/state}/pjp-public-vocab/marks に 1 行 1 つ「<種類> <鍵> <UNIX 時刻>」で持つ (repo の外なので push されない)。
#
#   commit <40 桁の SHA>   その commit を確かめた
#   text <SHA-256>         その文を確かめた。鍵は、CRLF を LF にし、末尾の空白・タブ・CR・LF を外した文の SHA-256
#   file <SHA-256>         そのファイルを確かめた。鍵はバイトのままの SHA-256
#
# 出すものがどれも印にあれば通す。印は CLI の mark が付ける (1 段目に当たりがあれば付けない)。5000 行を超えたら新しい 4000 行に詰める。
#
# ## CLI (引数を渡すと hook でなく CLI になる。hook から切り離して、merge の前などにも呼べる)
#
#   public-vocab-guard.sh check|mark [--dir <repo>] [--text <文>]… [--text-file <f>]… [--file <f>]… [<rev>…]
#
# <rev>… は git rev-list に渡す (origin/main..HEAD・--no-walk <40 桁>… など)。何も渡さなければ、今の branch の push 先の remote の追跡
# ref から辿れない commit (HEAD --not --remotes=<push 先>)。check は使った一覧・1 段目の当たり・項目ごとの印の有無 (済・未と 40 桁の SHA
# か鍵。当たりがあれば commit の件名は出さない) を出し、当たりがあれば終了コード 1。mark は当たりが無ければ印を付ける。使い方の誤り・
# 読めないファイル・印を書けないときは 2。
#
# ## 通す口
#
# 単純コマンドの頭の PJP_PUBLIC_VOCAB=skip (2 段目を飛ばす。1 段目は流す) と PJP_PUBLIC_VOCAB=allow (両方を飛ばす)。env の引数・bash -c
# などの中にも効く。ほかの値は通さない。どちらも、ユーザーが検査をしない・それを出してよいと言ったときだけ使う (止めた文にも書く)。
# 押す commit が 1000 個を超える・コマンドが長すぎて読めない・同じコマンドの前の方のコマンドで確かめられないときは allow でだけ通す。
#
# ## 読み方
#
# コマンドの文字を awk で単純コマンドに分け (xref-guard.sh の lexer をそのまま写した。本文が同じかは nix/tests/hook-lexer-copy.test.sh
# が見る)、頭の VAR=値・包むコマンド・予約語を外し、bash -c・eval などに文字列で渡したものを読み直す (3 段まで)。cd と git -C は後ろの
# 単純コマンドの dir に効かせ、代入だけの単純コマンドは覚えて "$NAME" に入れ、同じコマンドの前の方で書いたファイルは書いた中身を読む
# (どれも xref-guard.sh と同じ)。script の中・関数・alias に入れたコマンドは見えない。引数の文の中の $( ) (cat のほか)・値の分からない
# 変数・$'…' の \n・\t のほかの escape は解けず、字のまま 1 段目にかける (印の鍵も字のまま。skip のときは 1 段目しか残らないので、
# 中身を確かめたい本文はファイルにして --body-file で渡す)。
#
# ## 黙る場面
#
#   - Bash 以外・push と gh・glab を含まないコマンド・jq か awk が無い・入力が壊れている。tool の流れを止めないよう、何があっても
#     exit 0 で終える
#
# ## 登録
#
# Bash の hook の入口 bash-hooks.sh が PreToolUse で流す (入口の登録は scripts/bootstrap-claude-hook.sh)。Codex CLI
# (nix/files/codex/hooks/codex-hooks.sh) と Antigravity (nix/files/agy/hooks/agy-hooks.sh) でも、シェルの道具の PreToolUse で入口が流す (入力を
# Claude Code の形に直し、deny をそのエージェントの形に直す)。
#
# Windows の Claude Code では、同じふるまいを Rust に写した win/runner/src/hooks/guard/vocab.rs が動く (dotfiles-claude.exe claude-hook
# public-vocab-guard。PowerShell の tool のコマンドも読み、Windows の runner が matcher Bash|PowerShell で登録する。CLI は dotfiles-claude.exe
# public-vocab check|mark)。ここを直したら、そちらも同じに直す (win-runner の CI が、nix/tests/public-vocab-guard.test.sh を Rust の写しにも流す)。

set -u -o pipefail

if (($# == 0)); then
  # 黙って抜ける場合も、先に stdin を読み切る (書き手の Claude Code を待たせない)。入口 bash-hooks.sh から読まれたときは、入口が読んだ入力を使う
  input=${dotfiles_hook_input-$(cat)} || exit 0
  # 安い前段: push も gh も glab も無い入力は読まない (この hook は Bash のたびに走る)
  [[ ${input} == *push* || ${input} == *gh* || ${input} == *glab* ]] || exit 0
  command -v jq &>/dev/null || exit 0

  # 入力の 1 項目を取り出す。無い・壊れている → 空文字 (入口 bash-hooks.sh から読まれたときは、入口の field を使う)
  declare -F field >/dev/null || field() {
    jq -r "$1 // empty" <<<"${input}" 2>/dev/null || true
  }

  [[ $(field '.tool_name') == Bash ]] || exit 0
  cmd=$(field '.tool_input.command')
  cwd=$(field '.cwd')
  [[ -n ${cwd} && -d ${cwd} ]] || cwd=${PWD}
  [[ ${cmd} == *push* ]] \
    || [[ ${cmd} == *gh* && (${cmd} == *pr* || ${cmd} == *issue* || ${cmd} == *release* || ${cmd} == *api* || ${cmd} == *repo*) ]] \
    || [[ ${cmd} == *glab* && (${cmd} == *mr* || ${cmd} == *issue*) ]] \
    || exit 0
fi

# コマンドの文字を単純コマンドに分ける awk (xref-guard.sh の lexer の写し。上の「読み方」)
read -r -d '' lexer <<'AWK' || true
BEGIN { US = "\037"; RSEP = "\036" }
{ src = (NR == 1) ? $0 : src "\n" $0 }
END {
  lex(src)
  flush_cmd(0)
  # $( )・` `・<( ) の中は、外を読み終えてから別の単純コマンドとして読む (読む間に増えた分も)
  for (qi = 1; qi <= nq; qi++) {
    nh = 0
    pipein = 0
    lex(queue[qi])
    flush_cmd(0)
  }
  for (k = 1; k <= ncmd; k++) {
    printf "%s%s%s%s%s", cpipe[k], US, cstdin[k], US, coutf[k]
    if (cnw[k] > 0) printf "%s%s", US, cwords[k]
    printf "%s", RSEP
  }
}

function add_char(ch) { word = word ch; inword = 1 }

function flush_word() {
  if (inword) {
    if (skip == 1) {
      skip = 0
    } else if (skip == 2) {
      cur_stdin = "F" word
      skip = 0
    } else if (skip == 3) {
      cur_stdin = "H" word "\n"
      skip = 0
    } else if (skip == 4) {
      cur_outf = word
      skip = 0
    } else {
      if (word == "[[") inbr = 1
      if (word == "]]") inbr = 0
      words[++nw] = word
    }
  }
  word = ""
  inword = 0
}

# 単純コマンドを 1 つ閉じる。pipe が 1 なら、次の単純コマンドの stdin はこのコマンドの出力
function flush_cmd(pipe,   k, line, stored) {
  flush_word()
  stored = 0
  if (nw > 0 || cur_stdin != "" || own_hd) {
    line = ""
    for (k = 1; k <= nw; k++) line = line (k > 1 ? US : "") words[k]
    ncmd++
    cwords[ncmd] = line
    cnw[ncmd] = nw
    cpipe[ncmd] = pipein ? "P" : "-"
    cstdin[ncmd] = cur_stdin
    coutf[ncmd] = cur_outf
    stored = 1
  }
  nw = 0
  skip = 0
  inbr = 0
  cur_stdin = ""
  cur_outf = ""
  own_hd = 0
  # a |<改行> b のように、空のコマンドではパイプを切らない
  if (stored || pipe) pipein = pipe
}

# heredoc の本文を hbody に入れ、本文を飛ばした先 (終わりの印の行の次) を返す。<<- でなければ印の行を 1 回の index で
# 探す (1 行ずつ substr で切り出すと、長い heredoc で二乗になる)
function heredoc_read(s, pos, n, delim, strip,   k, rest, eol, line) {
  if (!strip) {
    k = index("\n" substr(s, pos) "\n", "\n" delim "\n")
    if (k > 0) {
      hbody = substr(s, pos, k - 1)
      return pos + k + length(delim)
    }
    hbody = substr(s, pos)
    return n + 1
  }
  hbody = ""
  while (pos <= n) {
    rest = substr(s, pos)
    eol = index(rest, "\n")
    if (eol > 0) { line = substr(rest, 1, eol - 1); pos += eol } else { line = rest; pos = n + 1 }
    sub(/^\t+/, "", line)
    if (line == delim) break
    hbody = hbody line "\n"
  }
  return pos
}

# s の j 文字目の " に対応する " の位置
function dq_end(s, j,   n, d) {
  n = length(s)
  for (j++; j <= n; j++) {
    d = substr(s, j, 1)
    if (d == "\\") { j++; continue }
    if (d == "\"") return j
    if (d == "$" && substr(s, j + 1, 1) == "(") { j = paren_end(s, j + 1); continue }
    if (d == "`") { j = bt_end(s, j); continue }
  }
  return n + 1
}

# s の j 文字目の ` に対応する ` の位置
function bt_end(s, j,   n, d) {
  n = length(s)
  for (j++; j <= n; j++) {
    d = substr(s, j, 1)
    if (d == "\\") { j++; continue }
    if (d == "`") return j
  }
  return n + 1
}

# s の p 文字目の ( に対応する ) の位置。引用符・\・` `・heredoc の本文・コメントの中の括弧は数えない
function paren_end(s, p,   n, j, c, depth, nhd, hdl, hst, k, pos, delim, strip, prev) {
  n = length(s)
  depth = 0
  nhd = 0
  for (j = p; j <= n; j++) {
    c = substr(s, j, 1)
    if (c == "\\") { j++; continue }
    if (c == "'") {
      for (j++; j <= n && substr(s, j, 1) != "'"; j++) ;
      continue
    }
    if (c == "\"") { j = dq_end(s, j); continue }
    if (c == "`") { j = bt_end(s, j); continue }
    if (c == "(") { depth++; continue }
    if (c == ")") {
      depth--
      if (depth == 0) return j
      continue
    }
    if (c == "#") {
      prev = (j > 1) ? substr(s, j - 1, 1) : " "
      if (prev ~ /[ \t\n;&|(]/) {
        k = index(substr(s, j), "\n")
        if (k == 0) return n + 1
        j += k - 2
      }
      continue
    }
    if (c == "<" && substr(s, j + 1, 1) == "<") {
      if (substr(s, j + 2, 1) == "<") { j += 2; continue }
      j += 2
      strip = 0
      if (substr(s, j, 1) == "-") { strip = 1; j++ }
      while (substr(s, j, 1) == " " || substr(s, j, 1) == "\t") j++
      delim = ""
      for (; j <= n; j++) {
        c = substr(s, j, 1)
        if (c ~ /[ \t\n;&|<>()]/) break
        if (c == "'" || c == "\"" || c == "\\") continue
        delim = delim c
      }
      j--
      if (delim != "") { nhd++; hdl[nhd] = delim; hst[nhd] = strip }
      continue
    }
    if (c == "\n" && nhd > 0) {
      pos = j + 1
      for (k = 1; k <= nhd; k++) pos = heredoc_read(s, pos, n, hdl[k], hst[k])
      nhd = 0
      j = pos - 1
    }
  }
  return n + 1
}

# s の i 文字目からの (( … )) の終わり (算術の << を heredoc と読まない)
function arith_end(s, i,   n, j, q, d) {
  n = length(s)
  q = 0
  for (j = i; j <= n; j++) {
    d = substr(s, j, 1)
    if (d == "(") q++
    else if (d == ")") { q--; if (q == 0) return j }
  }
  return n
}

# $( ) の中の文字 → 語に入れる値。cat <<EOF … EOF だけなら本文 (末尾の改行は $( ) と同じく外す)、cat <file>・< <file>
# だけならファイルの印、ほかは中の文字のまま
function subst_value(inner,   t, n, i, c, strip, delim, e, p) {
  t = inner
  sub(/^[ \t\n]+/, "", t)
  if (t ~ /^cat[ \t]+(-[ \t]+)?<<[^<]/) {
    i = index(t, "<<") + 2
    n = length(t)
    strip = 0
    if (substr(t, i, 1) == "-") { strip = 1; i++ }
    while (substr(t, i, 1) == " " || substr(t, i, 1) == "\t") i++
    delim = ""
    for (; i <= n; i++) {
      c = substr(t, i, 1)
      if (c ~ /[ \t\n;&|<>()]/) break
      if (c == "'" || c == "\"" || c == "\\") continue
      delim = delim c
    }
    while (substr(t, i, 1) == " " || substr(t, i, 1) == "\t") i++
    if (delim != "" && substr(t, i, 1) == "\n") {
      e = heredoc_read(t, i + 1, n, delim, strip)
      if (substr(t, e) !~ /[^ \t\n]/) {
        sub(/\n+$/, "", hbody)
        return hbody
      }
    }
  }
  if (t ~ /^(cat[ \t]+|<[ \t]*)/) {
    p = t
    sub(/^(cat[ \t]+|<[ \t]*)/, "", p)
    sub(/[ \t\n]+$/, "", p)
    if (p ~ /^'[^']*'$/ || p ~ /^"[^"$`\\]*"$/) p = substr(p, 2, length(p) - 2)
    else if (p !~ /^[^ \t\n'"\\$`;&|<>()*?]+$/) p = ""
    if (p != "") return "\002" p "\003"
  }
  return "$(" inner ")"
}

# s の p 文字目の ( で始まる $( )・<( )・>( ) (kind は $ < >) を読み、語に値を足す。閉じる位置を返す
function subst(s, p, kind,   e, inner) {
  e = paren_end(s, p)
  inner = substr(s, p + 1, e - p - 1)
  queue[++nq] = inner
  if (kind == "$") add_char(subst_value(inner))
  else add_char(kind "(" inner ")")
  return e
}

# s の i 文字目の ` で始まる ` ` を読み、語に値を足す。閉じる位置を返す
function subst_bt(s, i,   e, inner) {
  e = bt_end(s, i)
  inner = substr(s, i + 1, e - i - 1)
  gsub(/\\`/, "`", inner)
  queue[++nq] = inner
  add_char(subst_value(inner))
  return e
}

# s の p 文字目の ' で始まる $'…' を読む (\n・\t を文字に戻す)。閉じる位置を返す
function ansi_c(s, p,   n, j, d, e) {
  n = length(s)
  inword = 1
  for (j = p + 1; j <= n; j++) {
    d = substr(s, j, 1)
    if (d == "\\") {
      e = substr(s, j + 1, 1)
      j++
      if (e == "n") word = word "\n"
      else if (e == "t") word = word "\t"
      else word = word e
      continue
    }
    if (d == "'") break
    word = word d
  }
  return j
}

function lex(s,   n, i, c, c2, d, j, k, q, pos, delim, strip, fd) {
  n = length(s)
  for (i = 1; i <= n; i++) {
    c = substr(s, i, 1)
    if (c == "\\") {
      c2 = substr(s, i + 1, 1)
      if (c2 != "\n") add_char(c2)
      i++
      continue
    }
    if (c == "'") {
      # 残りを substr で切り出すと、引用符の多い長いコマンドで二乗になる
      for (j = i + 1; j <= n && substr(s, j, 1) != "'"; j++) ;
      add_char(substr(s, i + 1, j - i - 1))
      i = j
      continue
    }
    if (c == "\"") {
      inword = 1
      for (i++; i <= n; i++) {
        d = substr(s, i, 1)
        if (d == "\\") {
          c2 = substr(s, i + 1, 1)
          if (c2 == "\"" || c2 == "\\" || c2 == "$" || c2 == "`") { word = word c2; i++; continue }
          if (c2 == "\n") { i++; continue }
          word = word d
          continue
        }
        if (d == "\"") break
        if (d == "$" && substr(s, i + 1, 1) == "(" && substr(s, i + 2, 1) != "(") { i = subst(s, i + 1, "$"); continue }
        if (d == "`") { i = subst_bt(s, i); continue }
        word = word d
      }
      continue
    }
    if (c == "$") {
      c2 = substr(s, i + 1, 1)
      if (c2 == "'") { i = ansi_c(s, i + 1); continue }
      if (c2 == "(" && substr(s, i + 2, 1) != "(") { i = subst(s, i + 1, "$"); continue }
      if (c2 == "(" || c2 == "{") {
        # $((…)) と ${…} は、対になる閉じ括弧までを語のまま足す
        q = 0
        for (j = i + 1; j <= n; j++) {
          d = substr(s, j, 1)
          if (d == c2) q++
          else if ((c2 == "(" && d == ")") || (c2 == "{" && d == "}")) { q--; if (q == 0) break }
        }
        add_char(substr(s, i, j - i + 1))
        i = j
        continue
      }
      add_char(c)
      continue
    }
    if (inbr && (c == "(" || c == ")" || c == "|" || c == "<" || c == ">" || c == "&")) { add_char(c); continue }
    if (c == "`") { i = subst_bt(s, i); continue }
    if (c == "(") {
      if (!inword && nw == 0 && substr(s, i + 1, 1) == "(") { i = arith_end(s, i); continue }
      flush_cmd(0)
      continue
    }
    if (c == ")" || c == ";") { flush_cmd(0); continue }
    if (c == "|") {
      if (substr(s, i + 1, 1) == "|") { i++; flush_cmd(0); continue }
      if (substr(s, i + 1, 1) == "&") i++
      flush_cmd(1)
      continue
    }
    if (c == "&") {
      if (substr(s, i + 1, 1) == ">") {
        # &> f・&>> f は stdout の書き先
        flush_word()
        i++
        if (substr(s, i + 1, 1) == ">") i++
        skip = 4
        continue
      }
      if (substr(s, i + 1, 1) == "&") i++
      flush_cmd(0)
      continue
    }
    if (c == "<" || c == ">") {
      # 2> の 2 は fd なので語にしない
      fd = ""
      if (inword && word ~ /^[0-9]+$/) { fd = word; word = ""; inword = 0 } else flush_word()
      c2 = substr(s, i + 1, 1)
      if (c2 == "(") { i = subst(s, i + 1, c); continue }
      if (c == "<" && c2 == "<") {
        if (substr(s, i + 2, 1) == "<") { i += 2; skip = 3; continue }
        # heredoc: 終わりの印を覚え、次の改行の後ろで本文を読む
        i += 2
        strip = 0
        if (substr(s, i, 1) == "-") { strip = 1; i++ }
        while (substr(s, i, 1) == " " || substr(s, i, 1) == "\t") i++
        delim = ""
        for (; i <= n; i++) {
          d = substr(s, i, 1)
          if (d ~ /[ \t\n;&|<>()]/) break
          if (d == "'" || d == "\"" || d == "\\") continue
          delim = delim d
        }
        i--
        nh++
        hd[nh] = delim
        hs[nh] = strip
        ho[nh] = ncmd + 1
        own_hd = 1
        continue
      }
      # < f は stdin のファイル、> f・>> f・>| f は stdout の書き先 (書いた中身を後ろの --body-file・-F で読む)。
      # <& <> >& と 2> などの先は捨てる
      if (c == "<") skip = (c2 != "&" && c2 != ">") ? 2 : 1
      else skip = (c2 != "&" && (fd == "" || fd == "1")) ? 4 : 1
      while (substr(s, i + 1, 1) ~ /[>&|]/) i++
      continue
    }
    if (c == "\n") {
      flush_cmd(0)
      if (nh > 0) {
        pos = i + 1
        for (k = 1; k <= nh; k++) {
          pos = heredoc_read(s, pos, n, hd[k], hs[k])
          cstdin[ho[k]] = "H" hbody
        }
        nh = 0
        i = pos - 1
      }
      continue
    }
    if (c == " " || c == "\t") { flush_word(); continue }
    if (c == "#" && !inword) {
      k = index(substr(s, i), "\n")
      if (k == 0) i = n; else i += k - 2
      continue
    }
    add_char(c)
  }
}
AWK

# 1 段目の突き合わせの awk (上の「禁止語の一覧」)。LC_ALL=C で流す (大文字小文字と端の判定を ASCII のバイトで決める)。
#
#   env: PVG_LIST (一覧のファイル)・PVG_MODE (log か text)・PVG_LABEL (text の名前)
#   入力: log は git log の出力 (下の stage1_log の形)、text は文
#   出力: 当たり 1 件 1 行「<場所>\t<一覧の行の番号>」(1 行の中では、当たる語ごとに 1 件)
read -r -d '' matcher <<'MATCH' || true
BEGIN {
  listf = ENVIRON["PVG_LIST"]
  mode = ENVIRON["PVG_MODE"]
  label = ENVIRON["PVG_LABEL"]
  np = 0
  while ((getline line < listf) > 0) {
    lno++
    if (lno == 1) sub(/^\357\273\277/, "", line)
    sub(/\r$/, "", line)
    sub(/^[ \t]+/, "", line)
    sub(/[ \t]+$/, "", line)
    if (line == "" || substr(line, 1, 1) == "#") continue
    np++
    pat[np] = tolower(line)
    pno[np] = lno
    plen[np] = length(line)
    pl[np] = (substr(pat[np], 1, 1) ~ /^[a-z0-9_]$/)
    pr[np] = (substr(pat[np], plen[np], 1) ~ /^[a-z0-9_]$/)
  }
  close(listf)
  if (np == 0) exit
}

# s に当たる語の、一覧の行の番号を空白で区切って返す
function hits(s,   t, n, k, from, i, p, b, a, out) {
  t = tolower(s)
  n = length(t)
  out = ""
  for (k = 1; k <= np; k++) {
    from = 1
    while (from <= n && (i = index(substr(t, from), pat[k])) > 0) {
      p = from + i - 1
      b = (p > 1) ? substr(t, p - 1, 1) : ""
      a = (p + plen[k] <= n) ? substr(t, p + plen[k], 1) : ""
      if (!(pl[k] && b ~ /^[a-z0-9_]$/) && !(pr[k] && a ~ /^[a-z0-9_]$/)) {
        out = out (out == "" ? "" : " ") pno[k]
        break
      }
      from = p + 1
    }
  }
  return out
}

function report(where, s,   h, m, j, arr) {
  h = hits(s)
  if (h == "") return
  m = split(h, arr, " ")
  for (j = 1; j <= m; j++) print where "\t" arr[j]
}

# 名前の後ろに「の」をつなぐ (ASCII で終わる名前は空白を挟む)
function sep(s) {
  return (substr(s, length(s), 1) ~ /^[ -~]$/) ? " の " : "の "
}

# "a/P b/P" (同じパスの両側) の P。違えば空
function gitpath(s,   L, p) {
  L = length(s)
  if (L < 7 || (L - 5) % 2 != 0) return ""
  p = (L - 5) / 2
  if (substr(s, 1, 2) != "a/" || substr(s, p + 3, 3) != " b/") return ""
  if (substr(s, 3, p) != substr(s, p + 6, p)) return ""
  return substr(s, 3, p)
}

# ファイルの節で、そのファイルの名前が分かった。isnew (足した・名前を変えた・写した) なら名前も見る。名前に当たれば、場所にパスを出さない
function newfile(p, isnew,   h, m, j, arr) {
  if (secdone) return
  secdone = 1
  h = hits(p)
  fileshow = (h == "") ? p : (fileno " 個目のファイル")
  if (isnew && h != "") {
    m = split(h, arr, " ")
    for (j = 1; j <= m; j++) print "commit " sha " の " fileno " 個目のファイルの名前\t" arr[j]
  }
}

function hunk(s) {
  inhunk = 1
  if (match(s, /\+[0-9]+/)) nline = substr(s, RSTART + 1, RLENGTH - 1) + 0
  else nline = 1
}

mode == "text" {
  nr++
  buf[nr] = $0
  next
}

substr($0, 1, 1) == "\036" {
  sha = substr($0, 2, 7)
  inmsg = 1
  mline = 0
  inhunk = 0
  fileno = 0
  next
}

inmsg {
  i = index($0, "\037")
  if (i > 0) {
    if (i > 1) {
      mline++
      report("commit " sha " の message の " mline " 行目", substr($0, 1, i - 1))
    }
    inmsg = 0
    next
  }
  mline++
  report("commit " sha " の message の " mline " 行目", $0)
  next
}

substr($0, 1, 11) == "diff --git " {
  fileno++
  inhunk = 0
  secdone = 0
  fileshow = fileno " 個目のファイル"
  dpath = gitpath(substr($0, 12))
  next
}

!inhunk {
  if (substr($0, 1, 14) == "new file mode ") {
    if (dpath != "") newfile(dpath, 1)
  } else if (substr($0, 1, 10) == "rename to ") {
    newfile(substr($0, 11), 1)
  } else if (substr($0, 1, 8) == "copy to ") {
    newfile(substr($0, 9), 1)
  } else if (substr($0, 1, 6) == "+++ b/") {
    newfile(substr($0, 7), 0)
  } else if (substr($0, 1, 3) == "@@ ") {
    hunk($0)
  }
  next
}

{
  if (substr($0, 1, 3) == "@@ ") {
    hunk($0)
    next
  }
  c = substr($0, 1, 1)
  if (c == "+") {
    report("commit " sha " の " fileshow sep(fileshow) nline " 行目", substr($0, 2))
    nline++
  } else if (c == " " || $0 == "") {
    nline++
  }
}

END {
  if (np == 0 || mode != "text") exit
  for (j = 1; j <= nr; j++) report((nr == 1) ? label : (label sep(label) j " 行目"), buf[j])
}
MATCH

# lexer に使う awk と、読むコマンドの長さの上限 (xref-guard.sh と同じ)。gawk・mawk は長い文字列の substr が速いので先に使う。
# ほかの awk (macOS の onetrue-awk) は長さの二乗で遅くなるので、上限を小さくする
pick_awk() {
  [[ -z ${awk_bin} ]] || return 0
  if awk_bin=$(command -v gawk) || awk_bin=$(command -v mawk); then
    lex_limit=65536
  else
    awk_bin="awk"
    lex_limit=16384
  fi
}
awk_bin=""
lex_limit=0

split_commands() {
  printf '%s' "$1" | LC_ALL=C "${awk_bin}" "${lexer}"
}

# byte_len <文字列>: バイト数 (awk は LC_ALL=C でバイトを読むので、読む長さもバイトで比べる)
byte_len() {
  LC_ALL=C
  printf '%s' "${#1}"
}

# expand_home <path>: 頭の ~・$HOME・${HOME} を置き換える (コマンドの語は展開していないので)
expand_home() {
  local d=$1
  # shellcheck disable=SC2016 # $HOME を文字のまま探す
  case ${d} in
    '${HOME}'*) d=${HOME}${d#'${HOME}'} ;;
    '$HOME'*) d=${HOME}${d#'$HOME'} ;;
  esac
  # shellcheck disable=SC2088 # ~ を文字のまま探す
  case ${d} in
    '~') d=${HOME} ;;
    '~/'*) d=${HOME}/${d#'~/'} ;;
  esac
  printf '%s' "${d}"
}

# join_dir <今の dir> <cd の引数>: cd の行き先。分からない (cd -・$( )・変数) なら今の dir (前の代入は入れる)
join_dir() {
  local d
  expand_value "$1" "$2"
  d=$(expand_home "${expanded}")
  case ${d} in
    '') printf '%s' "${HOME}" ;;
    - | *'$'* | *'`'* | *$'\002'*) printf '%s' "$1" ;;
    /*) printf '%s' "${d}" ;;
    *) printf '%s' "$1/${d}" ;;
  esac
}

# abs_path <dir> <path>: dir から見た path (/./ と // は詰める)
abs_path() {
  local p
  p=$(expand_home "$2")
  [[ ${p} == /* ]] || p="$1/${p}"
  while [[ ${p} == *'/./'* || ${p} == *'//'* ]]; do
    p=${p//\/.\//\/}
    p=${p//\/\//\/}
  done
  printf '%s' "${p}"
}

# remember_write <dir> <path> <中身が分かるか (1|0)> <中身>: 同じコマンドの前の方で書いたファイルを覚える (hook が走る時点では、
# まだ書かれていないか、古い中身のまま)
declare -A written=()
remember_write() {
  local p
  p=$(abs_path "$1" "$2")
  if (($3)); then
    written[${p}]="K$4"
  else
    written[${p}]="U"
  fi
}

# mark_dirty: 同じコマンドの前の方で、読むだけと分からないコマンド (commit・checkout・build・sed -i など) を見た。後ろの単純コマンドが
# 読むファイルと押す commit は、hook が走る時点の中身と違いうるので、確かめられないものとして扱う (前に書いたファイルの控えも)
dirty=0
mark_dirty() {
  local k
  dirty=1
  for k in "${!written[@]}"; do
    written[${k}]="U"
  done
}

# read_file <dir> <path>: ふつうのファイルなら頭の 1 MB を file_text に入れて 0 を返す (/dev/zero などで待たない)。同じコマンドの
# 前の方で書いたファイルは、書いた中身 (分からなければ 1)。前の方に変えうるコマンドがあれば、ほかのファイルも 1
read_file() {
  local p
  p=$(abs_path "$1" "$2")
  file_text=""
  if [[ -n ${written[${p}]+x} ]]; then
    [[ ${written[${p}]} == K* ]] || return 1
    file_text=${written[${p}]:1}
    return 0
  fi
  ((! dirty)) || return 1
  [[ -f ${p} && -r ${p} ]] || return 1
  file_text=$(head -c 1048576 -- "${p}" 2>/dev/null) || return 1
}

# url_parse <URL>: git の remote の URL を url_host (小文字)・url_path (host の後ろの path 全部。.git は外す)・url_slug (最後の 2 つ)・
# url_ssh (ssh の形なら 1)・url_scheme (http か https) に分ける。手元の path・file:// は 1
url_parse() {
  local u=$1 rest
  url_host=""
  url_slug=""
  url_path=""
  url_ssh=0
  url_scheme=https
  case ${u} in
    file://* | /* | ./* | ../* | '~'* | '') return 1 ;;
    *://*)
      case ${u} in
        ssh://* | git+ssh://* | ssh+git://*) url_ssh=1 ;;
        http://*) url_scheme=http ;;
      esac
      rest=${u#*://}
      url_host=${rest%%/*}
      url_host=${url_host##*@}
      url_host=${url_host%%:*}
      rest=${rest#*/}
      ;;
    *)
      [[ ${u} =~ ^([^@/:]+@)?([^/:]+):(.*)$ ]] || return 1
      url_host=${BASH_REMATCH[2]}
      rest=${BASH_REMATCH[3]}
      url_ssh=1
      ;;
  esac
  rest=${rest%/}
  rest=${rest%.git}
  rest=${rest#/}
  [[ ${rest} =~ ([^/]+)/([^/]+)$ ]] || return 1
  url_host=${url_host,,}
  url_slug="${BASH_REMATCH[1]}/${BASH_REMATCH[2]}"
  url_path=${rest}
  [[ -n ${url_host} ]]
}

# run_in <dir> <コマンド>…: dir で流す。10 秒で切る (timeout の無いマシンでは切らない)
run_in() {
  local dir=$1
  shift
  [[ -d ${dir} ]] || dir=${cwd}
  if command -v timeout &>/dev/null; then
    (cd -- "${dir}" && timeout 10 "$@" </dev/null)
  else
    (cd -- "${dir}" && "$@" </dev/null)
  fi
}

# ssh_host <host>: ssh の別名の本当の host 名 (ssh -G の hostname)。引けなければそのまま
ssh_host() {
  local out line
  if command -v ssh &>/dev/null && out=$(run_in "${cwd}" ssh -G "$1" 2>/dev/null); then
    while IFS= read -r line; do
      if [[ ${line} == "hostname "* ]]; then
        printf '%s' "${line#hostname }"
        return 0
      fi
    done <<<"${out}"
  fi
  printf '%s' "$1"
}

# classify <host> <ssh の形か (1|0)>: 行き先の種類を host_kind (github・gitlab・空) に、別名を解いた host を host_name に入れる
classify() {
  local h=${1,,}
  if [[ $2 == 1 && ${h} != github.com && ${h} != ssh.github.com && ${h} != gitlab.com ]]; then
    h=$(ssh_host "${h}")
    h=${h,,}
  fi
  host_name=${h}
  case ${h} in
    github.com | www.github.com | ssh.github.com)
      host_kind=github
      host_name=github.com
      ;;
    *gitlab*) host_kind=gitlab ;;
    *) host_kind="" ;;
  esac
}

# remote_slugs <dir>: dir の repo の remote の owner/repo を 1 行ずつ
remote_slugs() {
  local r u
  while IFS= read -r r; do
    [[ -n ${r} ]] || continue
    u=$(git -C "$1" remote get-url "${r}" 2>/dev/null </dev/null) || continue
    url_parse "${u}" && printf '%s\n' "${url_slug}"
  done < <(git -C "$1" remote 2>/dev/null </dev/null)
}

# first_slug <dir>: dir の repo の最初の remote の owner/repo (無ければ空)
first_slug() {
  local s
  s=$(remote_slugs "$1")
  printf '%s' "${s%%$'\n'*}"
}

# first_err <ファイル>: 空でない最初の行
first_err() {
  local l
  while IFS= read -r l; do
    if [[ -n ${l//[[:space:]]/} ]]; then
      printf '%s' "${l}"
      return 0
    fi
  done <"$1"
}

# visibility <dir> <[host/]owner/repo か空 (dir の repo)>: GitHub の公開範囲を vis (PUBLIC・PRIVATE・INTERNAL か空)・vis_name
# (owner/repo)・vis_why (引けなかったわけ) に入れる。同じ repo は 1 回の実行で 1 回だけ引く
declare -A vis_seen=()
visibility() {
  local dir=$1 target=$2 key out rc errf first
  local -a args=(repo view)
  key=${target:-dir:${dir}}
  if [[ -n ${vis_seen[${key}]+x} ]]; then
    IFS=$'\037' read -r vis vis_name vis_why <<<"${vis_seen[${key}]}"
    return 0
  fi
  vis=""
  vis_name=""
  vis_why=""
  if ! command -v gh &>/dev/null; then
    vis_why="gh が見つからない"
  else
    [[ -z ${target} ]] || args+=("${target}")
    args+=(--json "nameWithOwner,visibility")
    errf=$(mktemp "${TMPDIR:-/tmp}/public-vocab-guard.XXXXXX") || errf=/dev/null
    out=$(run_in "${dir}" gh "${args[@]}" 2>"${errf}")
    rc=$?
    if ((rc == 124)); then
      vis_why="gh が 10 秒で返らなかった"
    elif ((rc != 0)); then
      first=""
      [[ ${errf} == /dev/null ]] || first=$(first_err "${errf}")
      vis_why="gh: ${first:-終了コード ${rc}}"
    else
      vis=$(jq -r '.visibility // empty | ascii_upcase' <<<"${out}" 2>/dev/null)
      vis_name=$(jq -r '.nameWithOwner // empty' <<<"${out}" 2>/dev/null)
      [[ -n ${vis} ]] || vis_why="gh の出力を読めない"
    fi
    [[ ${errf} == /dev/null ]] || rm -f -- "${errf}"
  fi
  vis_seen[${key}]="${vis}"$'\037'"${vis_name}"$'\037'"${vis_why}"
}

# urlencode <文字列>: RFC 3986 の unreserved のほかを %XX にする (バイトごと)
urlencode() {
  local LC_ALL=C s=$1 out="" c i
  for ((i = 0; i < ${#s}; i++)); do
    c=${s:i:1}
    case ${c} in
      [A-Za-z0-9._~-]) out+=${c} ;;
      *)
        printf -v c '%%%02X' "'${c}"
        out+=${c}
        ;;
    esac
  done
  printf '%s' "${out}"
}

# gl_visibility <host> <project の path> <http|https>: GitLab の project を資格情報なしで引き、200 なら vis=PUBLIC、401・404 なら
# PRIVATE (public でない。internal・private は名前を出さずに 404 を返す)、ほかは空と vis_why (403 は前に置いた CDN などが断ることが
# あり、public かどうか分からない)
gl_visibility() {
  local key="gl:$1/$2" code rc errf first
  if [[ -n ${vis_seen[${key}]+x} ]]; then
    IFS=$'\037' read -r vis vis_name vis_why <<<"${vis_seen[${key}]}"
    return 0
  fi
  vis=""
  vis_name=$2
  vis_why=""
  if ! command -v curl &>/dev/null; then
    vis_why="curl が見つからない"
  else
    errf=$(mktemp "${TMPDIR:-/tmp}/public-vocab-guard.XXXXXX") || errf=/dev/null
    code=$(run_in "${cwd}" curl -q -sS -o /dev/null -w '%{http_code}' --max-time 10 "$3://$1/api/v4/projects/$(urlencode "$2")" 2>"${errf}")
    rc=$?
    if ((rc == 124)); then
      vis_why="curl が 10 秒で返らなかった"
    elif ((rc != 0)); then
      first=""
      [[ ${errf} == /dev/null ]] || first=$(first_err "${errf}")
      vis_why="curl: ${first:-終了コード ${rc}}"
    else
      case ${code} in
        200) vis=PUBLIC ;;
        401 | 404) vis=PRIVATE ;;
        *) vis_why="GitLab の API が HTTP ${code} を返した" ;;
      esac
    fi
    [[ ${errf} == /dev/null ]] || rm -f -- "${errf}"
  fi
  vis_seen[${key}]="${vis}"$'\037'"${vis_name}"$'\037'"${vis_why}"
}

# expand_value <dir> <語>: 語の値を expanded に入れる。ちょうど $NAME・${NAME} で前に代入を見たなら、その値。$(cat <file>) の印は
# ファイルの中身 (末尾の改行は外す。読めなければ $(cat <file>) の文字のままにし、expanded_bad を 1 にする)
declare -A vars=()
expand_value() {
  local v=$2 out="" rest path
  expanded_bad=0
  if [[ ${v} =~ ^\$\{?([A-Za-z_][A-Za-z0-9_]*)\}?$ && -n ${vars[${BASH_REMATCH[1]}]+x} ]]; then
    v=${vars[${BASH_REMATCH[1]}]}
  fi
  while [[ ${v} == *$'\002'*$'\003'* ]]; do
    out+=${v%%$'\002'*}
    rest=${v#*$'\002'}
    path=${rest%%$'\003'*}
    if read_file "$1" "${path}"; then
      out+=${file_text}
    else
      out+="\$(cat ${path})"
      expanded_bad=1
    fi
    v=${rest#*$'\003'}
  done
  expanded=${out}${v}
}

# remember <NAME=値>…: 代入を覚える (後ろの "$NAME" に入れる)
remember() {
  local a
  for a in "$@"; do
    [[ ${a} == *=* && ${a%%=*} =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] && vars[${a%%=*}]=${a#*=}
  done
  return 0
}

# --- 禁止語の一覧・鍵・印

deny_looked=0
deny_list=""
deny_count=0
deny_tried=()
# find_deny_list: 一覧の置き場を決め (上の「禁止語の一覧」)、語の数を deny_count に入れる
find_deny_list() {
  ((deny_looked)) && return 0
  deny_looked=1
  local root c line ws=$' \t' seen=$'\n' first=1
  local -a cands=()
  if [[ -n ${PJP_PUBLIC_VOCAB_DENY+x} ]]; then
    [[ -z ${PJP_PUBLIC_VOCAB_DENY} ]] || cands=("${PJP_PUBLIC_VOCAB_DENY}")
  else
    [[ -z ${DOTFILES_PRIVATE_DIR:-} ]] || cands+=("${DOTFILES_PRIVATE_DIR%/}/public-vocab/deny.txt")
    if command -v ghq &>/dev/null && root=$(ghq root 2>/dev/null </dev/null) && [[ -n ${root} ]]; then
      cands+=("${root%/}/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt")
    fi
    cands+=("${HOME}/ghq/github.com/pollenjp/dotfiles-private/public-vocab/deny.txt")
  fi
  for c in "${cands[@]}"; do
    [[ ${seen} != *$'\n'"${c}"$'\n'* ]] || continue
    seen+="${c}"$'\n'
    deny_tried+=("${c}")
    if [[ -f ${c} && -r ${c} ]]; then
      deny_list=${c}
      break
    fi
  done
  [[ -n ${deny_list} ]] || return 0
  while IFS= read -r line || [[ -n ${line} ]]; do
    if ((first)); then
      line=${line#$'\xef\xbb\xbf'}
      first=0
    fi
    line=${line%$'\r'}
    line=${line#"${line%%[!"${ws}"]*}"}
    line=${line%"${line##*[!"${ws}"]}"}
    [[ -z ${line} || ${line} == '#'* ]] || deny_count=$((deny_count + 1))
  done <"${deny_list}"
}

# tried_text: 探した所を「・」でつなぐ
tried_text() {
  local IFS=$'\n' t
  t="${deny_tried[*]}"
  t=${t//$'\n'/・}
  printf '%s' "${t:-なし}"
}

# sha256_in: stdin の SHA-256 (16 進の小文字)。道具 (sha256sum・shasum) が無ければ 1
sha256_in() {
  local h
  if command -v sha256sum &>/dev/null; then
    h=$(sha256sum) || return 1
  elif command -v shasum &>/dev/null; then
    h=$(shasum -a 256) || return 1
  else
    return 1
  fi
  printf '%s' "${h%% *}"
}

# text_key <文>: 文の印の鍵 (CRLF を LF にし、末尾の空白・タブ・CR・LF を外した文の SHA-256) を key_out に入れる
text_key() {
  local t=$1
  t=${t//$'\r\n'/$'\n'}
  while [[ -n ${t} ]]; do
    case ${t: -1} in
      ' ' | $'\t' | $'\r' | $'\n') t=${t:0:${#t}-1} ;;
      *) break ;;
    esac
  done
  key_out=$(printf '%s' "${t}" | sha256_in)
}

# file_key <path>: ファイルの印の鍵 (バイトのままの SHA-256) を key_out に入れる
file_key() {
  key_out=$(sha256_in <"$1")
}

marks_file() {
  printf '%s/pjp-public-vocab/marks' "${XDG_STATE_HOME:-${HOME}/.local/state}"
}

declare -A marked=()
marks_state=""
# load_marks: 印を marked に読む (1 回だけ)。読めなければ marks_state=bad
load_marks() {
  [[ -z ${marks_state} ]] || return 0
  local f k h rest
  f=$(marks_file)
  marks_state=ok
  [[ -e ${f} ]] || return 0
  if [[ ! -r ${f} ]]; then
    marks_state=bad
    return 0
  fi
  while IFS=' ' read -r k h rest; do
    [[ -z ${k} || -z ${h} ]] || marked["${k} ${h}"]=1
  done <"${f}"
}

# is_marked <種類と鍵>: 印があるか。印のファイルは、初めて引くときに読む (引かないコマンドで、読めないことを知らせない)
is_marked() {
  load_marks
  [[ -n ${marked["$1"]+x} ]]
}

# --- 1 段目

# stage1_text <名前> <文>: 文の当たりを出す (場所 \t 一覧の行)
stage1_text() {
  printf '%s' "$2" | PVG_LIST="${deny_list}" PVG_MODE=text PVG_LABEL="$1" LC_ALL=C "${awk_bin}" "${matcher}"
}

# stage1_file <名前> <path>: ファイルの頭の 8 MB (NUL を除く) の当たりを出す
stage1_file() {
  head -c 8388608 -- "$2" 2>/dev/null | tr -d '\000' | PVG_LIST="${deny_list}" PVG_MODE=text PVG_LABEL="$1" LC_ALL=C "${awk_bin}" "${matcher}"
}

# stage1_log <dir> <sha>…: commit の message・足した行・ファイルの名前の当たりを出す。git log が落ちたら 1
stage1_log() {
  local dir=$1
  shift
  printf '%s\n' "$@" \
    | git -C "${dir}" -c core.quotePath=false log --stdin --no-walk=unsorted -p -M --no-color --no-ext-diff --no-textconv \
      --no-relative --src-prefix=a/ --dst-prefix=b/ --format='%x1e%H%n%B%x1f' 2>/dev/null \
    | PVG_LIST="${deny_list}" PVG_MODE=log PVG_LABEL="" LC_ALL=C "${awk_bin}" "${matcher}"
}

# --- 1 つのコマンドが出すもの (job) と、確かめた結果

hit_sections=()
block_sections=()
need_sections=()
fixes=()
s1_skipped=0

# job_reset: job の欄を空にする
job_reset() {
  job_label=""
  job_dir=${cwd}
  job_dest=""
  job_target=""
  job_ghost=""
  job_gpath=""
  job_scheme=https
  job_name=""
  job_why=""
  job_hint=""
  job_commits=()
  job_over=0
  job_texts=()
  job_tlabels=()
  job_files=()
  job_flabels=()
  job_names=()
  job_nlabels=()
  job_special=()
  job_blocks=()
}

add_fix() {
  [[ " ${fixes[*]} " == *" $1 "* ]] || fixes+=("$1")
}

# run_stage1: job の出すものに 1 段目を流し、当たりを s1_out (場所 \t 一覧の行。1 行 1 件) に入れる。流せなければ s1_fail に理由
run_stage1() {
  local out i
  s1_out=""
  s1_fail=""
  find_deny_list
  if [[ -z ${deny_list} ]]; then
    s1_skipped=1
    return 0
  fi
  ((deny_count > 0)) || return 0
  if ((${#job_commits[@]} > 0)); then
    if out=$(stage1_log "${job_dir}" "${job_commits[@]}"); then
      s1_out+=${out:+${out}$'\n'}
    else
      s1_fail="押す commit の差分を読めない (git log が落ちた)"
    fi
  fi
  for ((i = 0; i < ${#job_texts[@]}; i++)); do
    out=$(stage1_text "${job_tlabels[i]}" "${job_texts[i]}")
    s1_out+=${out:+${out}$'\n'}
  done
  for ((i = 0; i < ${#job_names[@]}; i++)); do
    out=$(stage1_text "${job_nlabels[i]}" "${job_names[i]}")
    s1_out+=${out:+${out}$'\n'}
  done
  for ((i = 0; i < ${#job_files[@]}; i++)); do
    [[ -f ${job_files[i]} ]] || continue
    out=$(stage1_file "${job_flabels[i]}" "${job_files[i]}")
    s1_out+=${out:+${out}$'\n'}
  done
  s1_out=${s1_out%$'\n'}
}

# hit_lines <s1_out の形> <見せる数>: 「- <場所> (一覧の N 行目)」の行にする (同じ行は 1 つ)
hit_lines() {
  local line n=0 shown=0 lines="" where no
  local -A seen=()
  while IFS= read -r line; do
    [[ -n ${line} && -z ${seen[${line}]+x} ]] || continue
    seen[${line}]=1
    n=$((n + 1))
    if ((shown < $2)); then
      where=${line%$'\t'*}
      no=${line##*$'\t'}
      lines+="- ${where} (一覧の ${no} 行目)"$'\n'
      shown=$((shown + 1))
    fi
  done <<<"$1"
  ((n <= shown)) || lines+="- ほか $((n - shown)) 件"$'\n'
  printf '%s' "${lines%$'\n'}"
}

# commit_subjects <dir> <sha>…: 「<40 桁> <件名>」を 1 行ずつ
commit_subjects() {
  local dir=$1
  shift
  printf '%s\n' "$@" | git -C "${dir}" log --stdin --no-walk=unsorted --format='%H %s' 2>/dev/null
}

# need_lines: 印の無い出すものを「- …」の行で need_out に入れる (commit は 10 個まで)。検査して印を付けられるものがあれば check、
# 読めないファイルがあれば nofile、印を付けられない操作 (job_special) があれば ask を fixes に足す (止める文のどうするかを、emit が
# これで選ぶ)
need_lines() {
  local i n=0 sha subj line
  local -a todo=()
  need_out=""
  for sha in "${job_commits[@]}"; do
    is_marked "commit ${sha}" || todo+=("${sha}")
  done
  if ((${#todo[@]} > 0)); then
    add_fix check
    while IFS= read -r line; do
      [[ -n ${line} ]] || continue
      n=$((n + 1))
      ((n <= 10)) || continue
      sha=${line%% *}
      subj=${line#* }
      need_out+="- commit ${sha:0:7}「${subj}」"$'\n'
    done < <(commit_subjects "${job_dir}" "${todo[@]:0:10}")
    ((${#todo[@]} <= 10)) || need_out+="- ほか $((${#todo[@]} - 10)) 個の commit"$'\n'
  fi
  for ((i = 0; i < ${#job_texts[@]}; i++)); do
    if ! text_key "${job_texts[i]}" || [[ -z ${key_out} ]]; then
      need_out+="- ${job_tlabels[i]} (SHA-256 を出す道具 (sha256sum・shasum) が無く、印を確かめられない)"$'\n'
      add_fix check
    elif ! is_marked "text ${key_out}"; then
      need_out+="- ${job_tlabels[i]} (印の鍵 text:${key_out:0:12})"$'\n'
      add_fix check
      add_fix text
    fi
  done
  for ((i = 0; i < ${#job_files[@]}; i++)); do
    if [[ ! -f ${job_files[i]} || ! -r ${job_files[i]} ]]; then
      need_out+="- ${job_flabels[i]} (ファイルを読めない)"$'\n'
      add_fix nofile
    elif ! file_key "${job_files[i]}" || [[ -z ${key_out} ]]; then
      need_out+="- ${job_flabels[i]} (SHA-256 を出す道具 (sha256sum・shasum) が無く、印を確かめられない)"$'\n'
      add_fix check
    elif ! is_marked "file ${key_out}"; then
      need_out+="- ${job_flabels[i]} (印の鍵 file:${key_out:0:12})"$'\n'
      add_fix check
    fi
  done
  for line in "${job_special[@]}"; do
    need_out+="- ${line}"$'\n'
    add_fix ask
  done
  need_out=${need_out%$'\n'}
}

# check_job <通す口の値 (空・skip・allow)>: job の出すものを、行き先が public (か公開範囲を引けない) なら 1 段目と印で確かめ、止める
# 理由の節を足す
check_job() {
  local mode=$1 name desc head lines
  ((${#job_commits[@]} + job_over + ${#job_texts[@]} + ${#job_files[@]} + ${#job_special[@]} + ${#job_blocks[@]} > 0)) || return 0
  [[ ${mode} != allow ]] || return 0
  case ${job_dest} in
    github) visibility "${job_dir}" "${job_target}" ;;
    gitlab) gl_visibility "${job_ghost}" "${job_gpath}" "${job_scheme}" ;;
    public)
      vis=PUBLIC
      vis_name=${job_name}
      vis_why=""
      ;;
    unknown)
      vis=""
      vis_name=${job_name}
      vis_why=${job_why}
      ;;
    *) return 0 ;;
  esac
  case ${vis} in
    PRIVATE | INTERNAL) return 0 ;;
  esac
  name=${vis_name:-${job_hint:-この dir の repo}}
  if [[ ${vis} == PUBLIC ]]; then
    desc="public な repo"
  else
    desc="公開範囲を確かめられない: ${vis_why}"
  fi
  head="${job_label} → ${name} (${desc}):"
  if ((job_over)); then
    block_sections+=("${head}"$'\n'"- 押す commit が 1000 個を超える (1 段目も 2 段目も流しきれない)")
    add_fix over
    return 0
  fi
  if ((${#job_blocks[@]} > 0)); then
    lines=$(printf -- '- %s\n' "${job_blocks[@]}")
    block_sections+=("${head}"$'\n'"${lines}")
    add_fix unread
    return 0
  fi
  run_stage1
  if [[ -n ${s1_fail} ]]; then
    block_sections+=("${head}"$'\n'"- ${s1_fail}")
    add_fix s1fail
  fi
  if [[ -n ${s1_out} ]]; then
    hit_sections+=("${head}"$'\n'"$(hit_lines "${s1_out}" 20)")
  fi
  [[ ${mode} != skip ]] || return 0
  need_lines
  [[ -n ${need_out} ]] || return 0
  need_sections+=("${head}"$'\n'"${need_out}")
  [[ ${vis} == PUBLIC ]] || add_fix vis
}

# --- gh

# gh_target <[host/]owner/repo>: gh の -R・GH_REPO の値から、公開範囲を引く repo (job_target) と名前の目安 (job_hint) を決める
gh_target() {
  local v=${1%/} host
  if [[ ${v} == */*/* ]]; then
    host=${v%%/*}
    v=${v#*/}
  else
    host=${env_host:-github.com}
  fi
  job_hint=${v}
  job_target="${host,,}/${v}"
}

# gh_default <dir>: gh repo set-default が書く remote.<名前>.gh-resolved があれば、その repo を公開範囲を引く repo にする
gh_default() {
  local key val name u
  while read -r key val; do
    name=${key#remote.}
    name=${name%.gh-resolved}
    u=$(git -C "$1" remote get-url "${name}" 2>/dev/null </dev/null) || u=""
    if [[ ${val} == base ]]; then
      url_parse "${u}" || continue
      job_hint=${url_slug}
      job_target="${url_host}/${url_slug}"
    elif [[ ${val} == */* ]]; then
      url_parse "${u}" || url_host=github.com
      job_hint=${val}
      job_target="${url_host}/${val}"
    else
      continue
    fi
    return 0
  done < <(git -C "$1" config --get-regexp '^remote\..*\.gh-resolved$' 2>/dev/null </dev/null)
  return 1
}

# gh_dest <dir> <引数の URL の host> <引数の URL の owner/repo> <-R の値>: gh のコマンドの行き先を job に入れる (引数の URL → -R →
# GH_REPO → gh repo set-default → dir の repo)
gh_dest() {
  local dir=$1
  job_dest=github
  job_dir=${dir}
  if [[ -n $3 ]]; then
    job_hint=$3
    job_target="$2/$3"
  elif [[ -n $4 ]]; then
    gh_target "$4"
  elif [[ -n ${env_repo} ]]; then
    gh_target "${env_repo}"
  elif ! gh_default "${dir}"; then
    job_target=""
    job_hint=$(first_slug "${dir}")
  fi
}

# add_text <名前> <文>: job の出すものに文を足す
add_text() {
  job_tlabels+=("$1")
  job_texts+=("$2")
}

# add_value <名前> <dir> <語>: 語の値 (expand_value) を文として足す。中の $(cat <file>) のファイルを読めなければ、確かめられないもの
# (job_blocks) として足す
add_value() {
  expand_value "$2" "$3"
  if ((expanded_bad)); then
    job_blocks+=("$1 (中で読むファイルが無いか、同じコマンドの前の方で書き換えうるので、中身を確かめられない)")
  else
    add_text "$1" "${expanded}"
  fi
}

# add_file <名前> <絶対パス>: job の出すものにファイルを足す。同じコマンドの前の方で書く・書き換えうるファイルは、確かめられないもの
# として足す (hook が走る時点の中身は、出すときの中身と違いうる)
add_file() {
  if ((dirty)) || [[ -n ${written[$2]+x} ]]; then
    job_blocks+=("$1 (同じコマンドの前の方で書く・書き換えうるので、中身を確かめられない)")
    return 0
  fi
  job_flabels+=("$1")
  job_files+=("$2")
}

# add_body <名前> <dir> <-F・--body-file の値>: 本文のファイル (- は stdin) を読んで足す。読めなければ、確かめられないものとして足す
add_body() {
  if [[ $3 == - || $3 == /dev/stdin ]]; then
    if ((in_known)); then
      add_text "$1" "${in_text}"
    else
      job_blocks+=("$1 (stdin の中身を読めないので、確かめられない。ファイルに書いて渡す)")
    fi
  elif read_file "$2" "$3"; then
    add_text "$1" "${file_text}"
  else
    job_blocks+=("$1 (ファイルが無いか、同じコマンドの前の方で書き換えうるので、中身を確かめられない)")
  fi
}

# gh_texts <dir> <gh の後ろの語>…: gh pr|issue のタイトル・本文を job に足して確かめる (読み方は xref-guard.sh の gh_cmd と同じ)
gh_texts() {
  local dir=$1 kind="${2-} ${3-}" vshort vlong x v c i k dry=0
  local title="" title_set=0 body="" body_set=0 body_file="" bf_set=0 repo_flag="" arg_repo="" arg_host=""
  local head_t="タイトル" head_b="本文"
  case ${kind} in
    "pr create")
      vshort=tbFRBHalmprT
      vlong='|title|body|body-file|repo|base|head|assignee|label|milestone|project|reviewer|template|recover|'
      ;;
    "pr edit")
      vshort=tbFRBm
      vlong='|title|body|body-file|repo|base|milestone|add-assignee|remove-assignee|add-label|remove-label|add-project|remove-project|add-reviewer|remove-reviewer|'
      ;;
    "pr comment" | "issue comment")
      vshort=bFR
      vlong='|body|body-file|repo|'
      head_b="コメント"
      ;;
    "pr review")
      vshort=bFR
      vlong='|body|body-file|repo|'
      head_b="review の本文"
      ;;
    "pr merge")
      vshort=tbFRA
      vlong='|subject|body|body-file|repo|match-head-commit|author-email|'
      head_t="merge の commit の件名"
      head_b="merge の commit の本文"
      ;;
    "issue create")
      vshort=tbFRalmpT
      vlong='|title|body|body-file|repo|assignee|label|milestone|project|template|recover|'
      ;;
    "issue edit")
      vshort=tbFRm
      vlong='|title|body|body-file|repo|milestone|add-assignee|remove-assignee|add-label|remove-label|add-project|remove-project|'
      ;;
    "pr close" | "pr reopen" | "issue reopen")
      vshort=cR
      vlong='|comment|repo|'
      head_b="コメント"
      ;;
    "issue close")
      vshort=crR
      vlong='|comment|reason|repo|'
      head_b="コメント"
      ;;
    *) return 0 ;;
  esac
  shift 3
  local -a a=("$@")

  # gh_flag <短い名前か長い名前> <値>
  gh_flag() {
    case $1 in
      t | title | subject)
        title=$2
        title_set=1
        ;;
      b | body | c | comment)
        body=$2
        body_set=1
        ;;
      F | body-file)
        body_file=$2
        bf_set=1
        ;;
      R | repo) repo_flag=$2 ;;
    esac
  }
  for ((i = 0; i < ${#a[@]}; i++)); do
    x=${a[i]}
    case ${x} in
      --) break ;;
      --dry-run) dry=1 ;;
      --*=*)
        v=${x%%=*}
        gh_flag "${v#--}" "${x#*=}"
        ;;
      --*)
        if [[ ${vlong} == *"|${x#--}|"* ]]; then
          gh_flag "${x#--}" "${a[i + 1]-}"
          i=$((i + 1))
        fi
        ;;
      -[!-]*)
        for ((k = 1; k < ${#x}; k++)); do
          c=${x:k:1}
          [[ ${vshort} == *"${c}"* ]] || continue
          v=${x:k+1}
          if [[ -z ${v} ]]; then
            v=${a[i + 1]-}
            i=$((i + 1))
          fi
          gh_flag "${c}" "${v#=}"
          break
        done
        ;;
      *)
        if [[ ${x} =~ ^https?://([^/]+)/([^/]+)/([^/]+)/(pull|issues)/[0-9]+ ]]; then
          arg_host=${BASH_REMATCH[1],,}
          arg_repo="${BASH_REMATCH[2]}/${BASH_REMATCH[3]}"
        fi
        ;;
    esac
  done

  # gh pr create --dry-run は PR を作らない
  [[ ${kind} != "pr create" || ${dry} == 0 ]] || return 0
  job_reset
  job_label="gh ${kind}"
  gh_dest "${dir}" "${arg_host}" "${arg_repo}" "${repo_flag}"
  ((title_set)) && add_value "${head_t}" "${dir}" "${title}"
  ((body_set)) && add_value "${head_b}" "${dir}" "${body}"
  ((bf_set)) && add_body "${head_b}" "${dir}" "${body_file}"
  check_job "${l_mode}"
}

# gh_release <dir> <gh の後ろの語>…: gh release create・edit・upload のタイトル・notes・asset
gh_release() {
  local dir=$1 sub=$3 x v i title="" title_set=0 notes="" notes_set=0 nfile="" nf_set=0 repo_flag="" n=0 f label
  local vlong='|title|notes|notes-file|repo|target|discussion-category|notes-start-tag|tag|'
  local vshort=tnFR
  local -a pos=()
  shift 3
  local -a a=("$@")
  for ((i = 0; i < ${#a[@]}; i++)); do
    x=${a[i]}
    case ${x} in
      --)
        pos+=("${a[@]:i+1}")
        break
        ;;
      --*=*)
        v=${x#*=}
        case ${x%%=*} in
          --title) title=${v} title_set=1 ;;
          --notes) notes=${v} notes_set=1 ;;
          --notes-file) nfile=${v} nf_set=1 ;;
          --repo) repo_flag=${v} ;;
        esac
        ;;
      --*)
        if [[ ${vlong} == *"|${x#--}|"* ]]; then
          v=${a[i + 1]-}
          i=$((i + 1))
          case ${x} in
            --title) title=${v} title_set=1 ;;
            --notes) notes=${v} notes_set=1 ;;
            --notes-file) nfile=${v} nf_set=1 ;;
            --repo) repo_flag=${v} ;;
          esac
        fi
        ;;
      -[!-]*)
        if [[ ${vshort} == *"${x:1:1}"* ]]; then
          v=${x:2}
          if [[ -z ${v} ]]; then
            v=${a[i + 1]-}
            i=$((i + 1))
          fi
          v=${v#=}
          case ${x:1:1} in
            t) title=${v} title_set=1 ;;
            n) notes=${v} notes_set=1 ;;
            F) nfile=${v} nf_set=1 ;;
            R) repo_flag=${v} ;;
          esac
        fi
        ;;
      *) pos+=("${x}") ;;
    esac
  done
  job_reset
  job_label="gh release ${sub}"
  gh_dest "${dir}" "" "" "${repo_flag}"
  ((title_set)) && add_value "release のタイトル" "${dir}" "${title}"
  ((notes_set)) && add_value "notes" "${dir}" "${notes}"
  ((nf_set)) && add_body "notes" "${dir}" "${nfile}"
  if [[ ${sub} != edit ]]; then
    for x in "${pos[@]:1}"; do
      n=$((n + 1))
      f=$(abs_path "${dir}" "${x}")
      label=""
      if [[ ! -e ${f} && ${x} == *'#'* ]]; then
        label=${x#*#}
        f=$(abs_path "${dir}" "${x%%#*}")
      fi
      add_file "asset の ${n} 個目" "${f}"
      job_nlabels+=("asset の ${n} 個目の名前")
      job_names+=("${f##*/}${label:+ ${label}}")
    done
  fi
  check_job "${l_mode}"
}

# gh_api <dir> <gh の後ろの語>…: gh api (REST) で repos/<owner>/<repo>/… へ書くもの (POST・PUT・PATCH) のフィールドと --input
gh_api() {
  local dir=$1 x v i k method="" endpoint="" host="" input="" input_set=0 fields=0 owner repo public=0 private=0
  local -a kinds=() vals=()
  shift 2
  local -a a=("$@")
  for ((i = 0; i < ${#a[@]}; i++)); do
    x=${a[i]}
    case ${x} in
      -X | --method)
        method=${a[i + 1]-}
        i=$((i + 1))
        ;;
      --method=*) method=${x#*=} ;;
      -X?*) method=${x:2} ;;
      -f | --raw-field | -F | --field)
        kinds+=("${x}")
        vals+=("${a[i + 1]-}")
        i=$((i + 1))
        ;;
      --raw-field=* | --field=*)
        kinds+=("${x%%=*}")
        vals+=("${x#*=}")
        ;;
      -f?* | -F?*)
        kinds+=("${x:0:2}")
        vals+=("${x:2}")
        ;;
      --input)
        input=${a[i + 1]-}
        input_set=1
        i=$((i + 1))
        ;;
      --input=*)
        input=${x#*=}
        input_set=1
        ;;
      --hostname)
        host=${a[i + 1]-}
        i=$((i + 1))
        ;;
      --hostname=*) host=${x#*=} ;;
      -H | --header | -q | --jq | -t | --template | --cache | -p | --preview) i=$((i + 1)) ;;
      -*) ;;
      *) [[ -n ${endpoint} ]] || endpoint=${x} ;;
    esac
  done
  fields=${#kinds[@]}
  if [[ -z ${method} ]]; then
    if ((fields > 0 || input_set)); then method=POST; else method=GET; fi
  fi
  method=${method^^}
  [[ ${method} == POST || ${method} == PUT || ${method} == PATCH ]] || return 0
  endpoint=${endpoint#https://api.github.com/}
  endpoint=${endpoint#https://uploads.github.com/}
  endpoint=${endpoint#/}
  endpoint=${endpoint%%[?#]*}
  for ((k = 0; k < fields; k++)); do
    case ${vals[k]} in
      visibility=public | private=false) public=1 ;;
      visibility=private | visibility=internal | private=true) private=1 ;;
    esac
  done
  job_reset
  job_label="gh api"
  if [[ ${endpoint} =~ ^repos/([^/]+)/([^/]+)/?$ && ${method} != POST ]] && ((public)); then
    # repo の設定を書き換えて public にする
    job_dest=public
    job_name="${BASH_REMATCH[1]}/${BASH_REMATCH[2]}"
    job_special+=("repo を public にする (今までの全部の commit・issue・PR が公開される。印を付けられないので、いつも聞く)")
  elif [[ ${endpoint} == user/repos || ${endpoint} =~ ^orgs/[^/]+/repos$ ]]; then
    # repo を作る。private を渡さなければ public で作られる
    ((! private)) || return 0
    job_dest=public
    job_name="新しい repo"
  elif [[ ${endpoint} =~ ^repos/([^/]+)/([^/]+) ]]; then
    owner=${BASH_REMATCH[1]}
    repo=${BASH_REMATCH[2]}
    case "${owner}/${repo}" in
      *'{'* | *':owner'* | *':repo'*) gh_dest "${dir}" "" "" "" ;;
      *)
        job_dest=github
        job_dir=${dir}
        job_hint="${owner}/${repo}"
        host=${host:-${env_host:-github.com}}
        job_target="${host,,}/${owner}/${repo}"
        ;;
    esac
  else
    return 0
  fi
  for ((k = 0; k < fields; k++)); do
    v=${vals[k]}
    # repo を public にする欄は job_special が伝える (値に、検査する語は無い)
    [[ ${#job_special[@]} == 0 || (${v} != visibility=public && ${v} != private=false) ]] || continue
    x=${v%%=*}
    v=${v#*=}
    if [[ ${kinds[k]} == -F || ${kinds[k]} == --field ]] && [[ ${v} == @* ]]; then
      if [[ ${v} == @- ]]; then
        add_body "フィールド ${x}" "${dir}" -
      else
        add_file "フィールド ${x} のファイル" "$(abs_path "${dir}" "${v:1}")"
      fi
    else
      add_value "フィールド ${x}" "${dir}" "${v}"
    fi
  done
  if ((input_set)); then
    if [[ ${input} == - ]]; then
      add_body "--input (stdin)" "${dir}" -
    else
      add_file "--input のファイル" "$(abs_path "${dir}" "${input}")"
    fi
  fi
  check_job "${l_mode}"
}

# push_commits <dir> <押す先の remote の名前 (空なら無し)> <rev>…: 押す commit を job_commits に入れる (1000 個まで。超えたら job_over)。
# 押す先の remote の追跡 ref から辿れる commit は数えない。ほかの remote の追跡 ref から辿れる commit は、その remote が public と
# 分かったときだけ数えない (fork の upstream など。private な remote に先に押しただけの commit は、public には無い)。ほかの remote の
# 公開範囲は、押す先の remote だけを外して残る commit があるときだけ引く。gopts (git の前のオプション。dynamic scope で読む) を使う
gopts=()
push_commits() {
  local dir=$1 dest=$2 r u
  shift 2
  local -a revs=("$@") excl=() more=()
  job_commits=()
  job_over=0
  ((${#revs[@]} > 0)) || return 0
  [[ -z ${dest} ]] || excl+=("--remotes=${dest}")
  mapfile -t job_commits < <(git -C "${dir}" "${gopts[@]}" rev-list --max-count=1001 "${revs[@]}" --not "${excl[@]}" -- 2>/dev/null </dev/null)
  ((${#job_commits[@]} > 0)) || return 0
  while IFS= read -r r; do
    [[ -n ${r} && ${r} != "${dest}" ]] || continue
    [[ -n $(git -C "${dir}" "${gopts[@]}" for-each-ref --count=1 "refs/remotes/${r}/" 2>/dev/null </dev/null) ]] || continue
    u=$(git -C "${dir}" "${gopts[@]}" remote get-url "${r}" 2>/dev/null </dev/null) || continue
    url_parse "${u}" || continue
    classify "${url_host}" "${url_ssh}"
    case ${host_kind} in
      github) visibility "${dir}" "${host_name}/${url_slug}" ;;
      gitlab) gl_visibility "${host_name}" "${url_path}" "${url_scheme}" ;;
      *) continue ;;
    esac
    [[ ${vis} != PUBLIC ]] || more+=("--remotes=${r}")
  done < <(git -C "${dir}" "${gopts[@]}" remote 2>/dev/null </dev/null)
  if ((${#more[@]} > 0)); then
    mapfile -t job_commits < <(git -C "${dir}" "${gopts[@]}" rev-list --max-count=1001 "${revs[@]}" --not "${excl[@]}" "${more[@]}" -- \
      2>/dev/null </dev/null)
  fi
  if ((${#job_commits[@]} > 1000)); then
    job_over=1
    job_commits=("${job_commits[@]:0:1000}")
  fi
}

# commits_of <dir> <押す先の remote の名前 (空なら無し)>: dir の HEAD を押すときの commit (push_commits) を job_commits に入れる。同じ
# コマンドの前の方に変えうるコマンドがあれば、確かめられないものとして足す
commits_of() {
  [[ -d $1 && ${l_mode} != allow ]] || return 0
  if ((dirty)); then
    job_blocks+=("押す commit (同じコマンドの前の方のコマンドが、押す commit や branch を変えうるので、hook が走る時点では確かめられない)")
    return 0
  fi
  push_commits "$1" "$2" HEAD
}

# gh_repo <dir> <gh の後ろの語>…: gh repo create --public (説明・--push の commit) と gh repo edit (--visibility public・-d)
gh_repo() {
  local dir=$1 sub=$3 x v i public=0 push=0 src="" desc="" desc_set=0 visibility="" target="" template=""
  local vlong='|description|source|remote|homepage|team|template|gitignore|license|visibility|add-topic|remove-topic|default-branch|'
  local -a pos=()
  shift 3
  local -a a=("$@")
  for ((i = 0; i < ${#a[@]}; i++)); do
    x=${a[i]}
    case ${x} in
      --public) public=1 ;;
      --public=*) [[ ${x#*=} != true && ${x#*=} != 1 ]] || public=1 ;;
      --push) push=1 ;;
      -p | --template)
        template=${a[i + 1]-}
        i=$((i + 1))
        ;;
      --template=*) template=${x#*=} ;;
      -d | --description)
        desc=${a[i + 1]-}
        desc_set=1
        i=$((i + 1))
        ;;
      --description=*)
        desc=${x#*=}
        desc_set=1
        ;;
      -s | --source)
        src=${a[i + 1]-}
        i=$((i + 1))
        ;;
      --source=*) src=${x#*=} ;;
      --visibility)
        visibility=${a[i + 1]-}
        i=$((i + 1))
        ;;
      --visibility=*) visibility=${x#*=} ;;
      --*=*) ;;
      --*) [[ ${vlong} != *"|${x#--}|"* ]] || i=$((i + 1)) ;;
      -r | -h | -t | -g | -l) i=$((i + 1)) ;;
      -*) ;;
      *) pos+=("${x}") ;;
    esac
  done
  job_reset
  job_label="gh repo ${sub}"
  if [[ ${sub} == create ]]; then
    ((public)) || return 0
    job_dest=public
    job_name=${pos[0]:-新しい repo}
    ((desc_set)) && add_value "repo の説明" "${dir}" "${desc}"
    if [[ -n ${template} ]]; then
      job_special+=("テンプレートの repo の中身が public な repo に写る (印を付けられないので、いつも聞く)")
    fi
    if ((push)); then
      job_dir=$(abs_path "${dir}" "${src:-.}")
      commits_of "${job_dir}" ""
    fi
  else
    target=${pos[0]-}
    if [[ ${visibility,,} == public ]]; then
      job_dest=public
      job_name=${target:-$(first_slug "${dir}")}
      job_special+=("repo を public にする (今までの全部の commit・issue・PR が公開される。印を付けられないので、いつも聞く)")
    else
      gh_dest "${dir}" "" "" "${target}"
    fi
    ((desc_set)) && add_value "repo の説明" "${dir}" "${desc}"
  fi
  check_job "${l_mode}"
}

# gh_main <dir> <gh の後ろの語>…
# gh_main <dir> <gh の後ろの語>…: gh の出すコマンドを見る。手元のファイルや branch を書くもの (pr checkout・repo clone・download など)
# は cmd_dirty を 1 にする
gh_main() {
  local dir=$1 a1=${2-} a2=${3-}
  local -a rest=("${@:4}")
  [[ ${a2} != new ]] || a2=create
  case "${a1} ${a2}" in
    "pr create" | "pr edit" | "pr comment" | "pr review" | "pr merge" | "pr close" | "pr reopen" | "issue create" | "issue edit" | \
      "issue comment" | "issue close" | "issue reopen")
      gh_texts "${dir}" "${a1}" "${a2}" "${rest[@]}"
      ;;
    "release create" | "release edit" | "release upload") gh_release "${dir}" "${a1}" "${a2}" "${rest[@]}" ;;
    "repo create" | "repo edit") gh_repo "${dir}" "${a1}" "${a2}" "${rest[@]}" ;;
    "pr checkout" | "repo clone" | "repo sync" | "release download" | "run download" | "gist clone") cmd_dirty=1 ;;
    *) [[ ${a1} != api ]] || gh_api "${dir}" "${a1}" "${a2}" "${rest[@]}" ;;
  esac
}

# --- glab

# gl_dest <dir> <-R の値>: GitLab の行き先を job に入れる (-R の URL か path (host は GITLAB_HOST か gitlab.com)、無ければ dir の
# origin か、最初の GitLab の remote)。決まらなければ 1
gl_dest() {
  local dir=$1 r u host
  job_dest=gitlab
  job_dir=${dir}
  gl_remote=""
  if [[ -n $2 ]]; then
    if [[ $2 == *://* || $2 == *@*:* ]] && url_parse "$2"; then
      job_ghost=${url_host}
      job_gpath=${url_path}
      job_scheme=${url_scheme}
    else
      host=${env_glhost#*://}
      host=${host%%/*}
      job_ghost=${host:-gitlab.com}
      job_ghost=${job_ghost,,}
      job_gpath=${2#/}
      job_gpath=${job_gpath%/}
    fi
    job_hint=${job_gpath}
    return 0
  fi
  for r in origin $(git -C "${dir}" remote 2>/dev/null </dev/null); do
    u=$(git -C "${dir}" remote get-url "${r}" 2>/dev/null </dev/null) || continue
    url_parse "${u}" || continue
    classify "${url_host}" "${url_ssh}"
    [[ ${host_kind} == gitlab ]] || continue
    job_ghost=${host_name}
    job_gpath=${url_path}
    job_scheme=${url_scheme}
    job_hint=${url_path}
    gl_remote=${r}
    return 0
  done
  return 1
}

# glab_main <dir> <glab の後ろの語>…: glab mr・issue のタイトル・説明・コメントと、mr create --push の commit
glab_main() {
  local dir=$1 a1=${2-} a2=${3-} x i title="" title_set=0 desc="" desc_set=0 msg="" msg_set=0 sq="" sq_set=0 repo_flag="" push=0
  local note=0 merge=0 n=0
  local -a a=("${@:4}") attach=()
  [[ ${a2} != new ]] || a2=create
  [[ ${a1} != issue || ${a2} != comment ]] || a2=note
  case "${a1} ${a2}" in
    "mr note" | "mr comment" | "issue note") note=1 ;;
    "mr merge") merge=1 ;;
    "mr create" | "mr update" | "issue create" | "issue update") ;;
    "mr checkout" | "repo clone" | "release download")
      cmd_dirty=1
      return 0
      ;;
    *) return 0 ;;
  esac
  for ((i = 0; i < ${#a[@]}; i++)); do
    x=${a[i]}
    case ${x} in
      -t | --title)
        title=${a[i + 1]-}
        title_set=1
        i=$((i + 1))
        ;;
      --title=*)
        title=${x#*=}
        title_set=1
        ;;
      -d | --description)
        desc=${a[i + 1]-}
        desc_set=1
        i=$((i + 1))
        ;;
      --description=*)
        desc=${x#*=}
        desc_set=1
        ;;
      -m | --message)
        # -m は note・comment と merge のときだけ本文。ほかは milestone
        if ((note || merge)); then
          msg=${a[i + 1]-}
          msg_set=1
        fi
        i=$((i + 1))
        ;;
      --message=*)
        msg=${x#*=}
        msg_set=1
        ;;
      --squash-message)
        sq=${a[i + 1]-}
        sq_set=1
        i=$((i + 1))
        ;;
      --squash-message=*)
        sq=${x#*=}
        sq_set=1
        ;;
      --attach)
        attach+=("${a[i + 1]-}")
        i=$((i + 1))
        ;;
      --attach=*) attach+=("${x#*=}") ;;
      -R | --repo)
        repo_flag=${a[i + 1]-}
        i=$((i + 1))
        ;;
      --repo=*) repo_flag=${x#*=} ;;
      --push) push=1 ;;
      -a | --assignee | -l | --label | -u | --unlabel | --reviewer | -s | --source-branch | -b | --target-branch | -H | --head | \
        --related-issue | -w | --weight | --link-type | --linked-mr | -e | --epic | --milestone) i=$((i + 1)) ;;
      # 値をつなげた短いフラグ (-tTitle・-dText・-mText)
      -t?*)
        title=${x:2}
        title_set=1
        ;;
      -d?*)
        desc=${x:2}
        desc_set=1
        ;;
      -m?*)
        if ((note || merge)); then
          msg=${x:2}
          msg_set=1
        fi
        ;;
    esac
  done
  job_reset
  job_label="glab ${a1} ${a2}"
  gl_dest "${dir}" "${repo_flag}" || return 0
  ((title_set)) && add_value "タイトル" "${dir}" "${title}"
  if ((desc_set)) && [[ ${desc} != - ]]; then
    add_value "説明" "${dir}" "${desc}"
  fi
  if ((merge)); then
    ((msg_set)) && add_value "merge の commit の message" "${dir}" "${msg}"
    ((sq_set)) && add_value "squash の commit の message" "${dir}" "${sq}"
  elif ((note)); then
    if ((msg_set)); then
      add_value "コメント" "${dir}" "${msg}"
    elif ((in_known)); then
      # -m が無ければ、glab は stdin を本文として読む
      add_text "コメント" "${in_text}"
    else
      job_blocks+=("コメント (-m が無く、stdin の中身を読めないので、確かめられない)")
    fi
  fi
  for x in "${attach[@]}"; do
    n=$((n + 1))
    add_file "添付の ${n} 個目" "$(abs_path "${dir}" "${x}")"
  done
  if ((push)) && [[ ${a2} == create ]]; then
    commits_of "${dir}" "${gl_remote}"
  fi
  check_job "${l_mode}"
}

# --- git

# git_in <git の引数>…: push_job・commit_msg の dir と git の前のオプションで git を流す (エラーは捨てる)
git_in() {
  git -C "${dir}" "${gopts[@]}" "$@" 2>/dev/null </dev/null
}

# git_cmd <dir> <git の後ろの語>…: git push を見る。ほかのサブコマンドは、読むだけと分かっているもの (status・log・fetch・add など。
# remote・config・branch・tag・stash などは読むだけの形のとき) のほかを cmd_dirty にする (後ろの push と本文のファイルを確かめられない
# ものにする)。simple の local の l_mode・in_text・in_known を dynamic scope で読む
git_cmd() {
  local gdir=$1 sub=""
  shift
  local -a gopts=() a=("$@")
  while ((${#a[@]} > 0)); do
    case ${a[0]} in
      -C)
        gdir=$(join_dir "${gdir}" "${a[1]-}")
        a=("${a[@]:2}")
        ;;
      -c | --git-dir | --work-tree | --namespace | --config-env)
        gopts+=("${a[0]}" "${a[1]-}")
        a=("${a[@]:2}")
        ;;
      --git-dir=* | --work-tree=* | --namespace=* | --config-env=*)
        gopts+=("${a[0]}")
        a=("${a[@]:1}")
        ;;
      -*) a=("${a[@]:1}") ;;
      *)
        sub=${a[0]}
        a=("${a[@]:1}")
        break
        ;;
    esac
  done
  # git gh <コマンド> (GitHub へ gh の資格情報で通す dotfiles の git-gh) は、後ろの語を git の語として読む
  if [[ ${sub} == gh ]]; then
    sub=${a[0]-}
    a=("${a[@]:1}")
  fi
  local x n=0 ro=0
  # dotfiles-ref.LINT.IfChange(git-classify)
  case ${sub} in
    push) push_job "${gdir}" "${a[@]}" ;;
    # 見るだけ・index だけを変えるもの (commit・branch・HEAD・作業ツリーのファイルと、push の行き先の設定を変えない)
    '' | status | log | diff | show | rev-parse | ls-files | ls-remote | describe | show-ref | symbolic-ref | cat-file | rev-list | \
      shortlog | blame | grep | reflog | merge-base | name-rev | for-each-ref | var | version | help | add | count-objects | \
      check-ignore | check-attr | whatchanged | cherry | range-diff | verify-commit | verify-tag) ;;
    # fetch は remote-tracking ref を進めるだけ (押す commit は減る向きにしか変わらない)。2 つ目からの語の <src>:<dst> は手元の ref を書く
    fetch)
      for x in "${a[@]}"; do
        [[ ${x} != -* ]] || continue
        n=$((n + 1))
        ((n == 1)) || [[ ${x} != *:* ]] || cmd_dirty=1
      done
      ;;
    # 一覧・URL を見るだけのもの (最初のオプションでない語が無い・get-url・show) のほかは、押す先の URL を変えうる
    remote)
      for x in "${a[@]}"; do
        [[ ${x} == -* ]] || break
      done
      [[ ${#a[@]} == 0 || ${x} == -* || ${x} == get-url || ${x} == show ]] || cmd_dirty=1
      ;;
    # 読むもの (--get・--list と、get・list の形) のほかは、押す先・mirror・push.default などを書きうる
    config)
      for x in "${a[@]}"; do
        case ${x} in
          --get | --get-all | --get-regexp | --get-urlmatch | --get-color | --get-colorbool | --list | -l) ro=1 ;;
        esac
      done
      [[ ${a[0]-} != get && ${a[0]-} != list ]] || ro=1
      ((ro)) || cmd_dirty=1
      ;;
    branch | tag) git_ref_dirty "${sub}" "${a[@]}" ;;
    stash | worktree | notes) [[ ${a[0]-} == list || ${a[0]-} == show ]] || cmd_dirty=1 ;;
    *) cmd_dirty=1 ;;
  esac
  # dotfiles-ref.LINT.ThenChange(win/runner/src/hooks/guard/vocab.rs:git-classify)
}

# git_ref_dirty <branch|tag> <引数>…: branch・tag を付け替えるもの (-f・-m・-c など)・HEAD でない所に作るもの (名前と commit の 2 つ)・
# branch の upstream を変えるもの (-u・--set-upstream-to・--unset-upstream。引数なしの push の押す先が変わる) は cmd_dirty を 1 にする
# (後ろの push が、hook の見た時点と違う commit や行き先へ押しうる)。一覧・消す・HEAD に作るものは見るだけ
git_ref_dirty() {
  local kind=$1 x n=0 i
  shift
  local -a a=("$@")
  for ((i = 0; i < ${#a[@]}; i++)); do
    x=${a[i]}
    case ${kind}:${x} in
      *:--) break ;;
      *:-f | *:--force | branch:-m | branch:-M | branch:-c | branch:-C | branch:--move | branch:--copy | branch:-u* | \
        branch:--set-upstream-to | branch:--set-upstream-to=* | branch:--unset-upstream)
        cmd_dirty=1
        return 0
        ;;
      tag:-l | tag:--list | tag:-d | tag:--delete | tag:-v | tag:--verify | tag:-n* | branch:-d | branch:-D | branch:--delete | \
        branch:-l | branch:--list) return 0 ;;
      tag:-m | tag:-F | tag:-u | tag:--message | tag:--file | tag:--local-user) i=$((i + 1)) ;;
      *:-*) ;;
      *) n=$((n + 1)) ;;
    esac
  done
  ((n < 2)) || cmd_dirty=1
}

# remote_of <dir> <URL>: URL と同じ host と path の remote の名前 (無ければ空)
remote_of() {
  local r u want
  url_parse "$2" || return 0
  want="${url_host}/${url_path}"
  while IFS= read -r r; do
    u=$(git -C "$1" "${gopts[@]}" remote get-url "${r}" 2>/dev/null </dev/null) || continue
    url_parse "${u}" || continue
    if [[ "${url_host}/${url_path}" == "${want}" ]]; then
      printf '%s' "${r}"
      return 0
    fi
  done < <(git -C "$1" "${gopts[@]}" remote 2>/dev/null </dev/null)
}

# set_dest <種類 US host US owner/repo US path US scheme>: job の行き先の欄を入れる
set_dest() {
  local kind host slug path scheme
  IFS=$'\037' read -r kind host slug path scheme <<<"$1"
  if [[ ${kind} == github ]]; then
    job_dest=github
    job_target="${host}/${slug}"
    job_hint=${slug}
  else
    job_dest=gitlab
    job_ghost=${host}
    job_gpath=${path}
    job_scheme=${scheme}
    job_hint=${path}
  fi
}

# push_job <dir> <git push の後ろの語>…: 押す commit を確かめる (押す先と押す ref の決め方は xref-guard.sh の push_job と同じで、push の
# URL が複数ならどれも見る。数え方は push_commits)。同じコマンドの前の方に変えうるコマンドがあれば、確かめられないものとして止める。
# gopts (git の前のオプション) を dynamic scope で読む
push_job() {
  local dir=$1 x remote="" repo_opt="" all=0 mirror=0 tags=0 i k c src r cur url u d dest_remote="" computed=0 saved_over=0
  shift
  local -a a=("$@") pos=() specs=() revs=() urls=() dests=() excl=() saved=()
  for ((i = 0; i < ${#a[@]}; i++)); do
    x=${a[i]}
    case ${x} in
      --)
        pos+=("${a[@]:i+1}")
        break
        ;;
      # 削除・--dry-run は commit を送らない
      -h | --help | -n | --dry-run | -d | --delete) return 0 ;;
      --all | --branches) all=1 ;;
      --mirror) mirror=1 ;;
      --tags) tags=1 ;;
      --repo=*) repo_opt=${x#*=} ;;
      --repo | -o | --push-option | --receive-pack | --exec)
        [[ ${x} == --repo ]] && repo_opt=${a[i + 1]-}
        i=$((i + 1))
        ;;
      --*) ;;
      -*)
        for ((k = 1; k < ${#x}; k++)); do
          c=${x:k:1}
          [[ ${c} == n || ${c} == d ]] && return 0
          if [[ ${c} == o ]]; then
            ((k + 1 < ${#x})) || i=$((i + 1))
            break
          fi
        done
        ;;
      *) pos+=("${x}") ;;
    esac
  done

  # allow は両方の段を飛ばすので、何も引かない
  [[ ${l_mode} != allow ]] || return 0

  # 押す先: 引数・--repo、無ければ branch.<今>.pushRemote → remote.pushDefault → branch.<今>.remote → origin
  remote=${pos[0]:-${repo_opt}}
  cur=$(git_in symbolic-ref -q --short HEAD) || cur=""
  if [[ -z ${remote} ]]; then
    [[ -z ${cur} ]] || remote=$(git_in config --get "branch.${cur}.pushRemote")
    [[ -n ${remote} ]] || remote=$(git_in config --get remote.pushDefault)
    [[ -n ${remote} || -z ${cur} ]] || remote=$(git_in config --get "branch.${cur}.remote")
    [[ -n ${remote} ]] || remote=origin
  fi
  if [[ ${remote} != */* && -n $(git_in config --get "remote.${remote}.url") ]]; then
    mapfile -t urls < <(git_in remote get-url --push --all "${remote}")
    dest_remote=${remote}
  else
    url=$(git_in ls-remote --get-url "${remote}")
    urls=("${url:-${remote}}")
    dest_remote=$(remote_of "${dir}" "${url:-${remote}}")
  fi
  # 手元の path・file:// と、github.com・GitLab でない host は見ない
  for u in "${urls[@]}"; do
    url_parse "${u}" || continue
    classify "${url_host}" "${url_ssh}"
    [[ -n ${host_kind} ]] || continue
    dests+=("${host_kind}"$'\037'"${host_name}"$'\037'"${url_slug}"$'\037'"${url_path}"$'\037'"${url_scheme}")
  done
  if ((${#dests[@]} == 0)); then
    # remote の名前 (まだ無いものも) へ押すとき、同じコマンドの前の方のコマンドがその remote を足す・付け替えうるなら、押す先が決まらない
    if ((dirty)) && [[ ${remote} =~ ^[A-Za-z0-9_][A-Za-z0-9._-]*$ && ! -e $(abs_path "${dir}" "${remote}") ]]; then
      job_reset
      job_label="git push"
      job_dir=${dir}
      job_dest=unknown
      job_name=${remote}
      job_why="同じコマンドの前の方のコマンドが remote を足す・付け替えうるので、hook が走る時点では押す先が決まっていない"
      job_blocks+=("押す commit (押す先が決まらないので確かめられない)")
      check_job "${l_mode}"
    fi
    return 0
  fi

  # 押す ref: refspec の左 (+・tag <名前>・glob も)。無ければ remote.<名前>.push、それも無ければ HEAD
  specs=("${pos[@]:1}")
  if ((mirror)) || [[ $(git_in config --type=bool --get "remote.${remote}.mirror") == true ]]; then
    revs+=(--all)
  fi
  ((all)) && revs+=(--branches)
  ((tags)) && revs+=(--tags)
  if ((${#specs[@]} == 0 && ${#revs[@]} == 0)); then
    mapfile -t specs < <(git_in config --get-all "remote.${remote}.push")
    if ((${#specs[@]} == 0)); then
      # push.default=matching は、同じ名前の branch を全部押す
      if [[ $(git_in config --get push.default) == matching ]]; then specs=(:); else specs=(HEAD); fi
    fi
  fi
  for ((k = 0; k < ${#specs[@]}; k++)); do
    src=${specs[k]#+}
    if [[ ${src} == tag ]]; then
      src="refs/tags/${specs[k + 1]-}"
      k=$((k + 1))
    fi
    # : は同じ名前の branch を全部押す
    if [[ ${src} == : ]]; then
      revs+=(--branches)
      continue
    fi
    [[ ${src} != ^* ]] || continue
    src=${src%%:*}
    [[ -n ${src} ]] || continue
    if [[ ${src} == *'*'* ]]; then
      revs+=("--glob=${src}")
      continue
    fi
    expand_value "${dir}" "${src}"
    if r=$(git_in rev-parse --verify -q "${expanded}^{commit}"); then
      revs+=("${r}")
    elif r=$(git_in rev-parse --verify -q 'HEAD^{commit}'); then
      # 解けない ref (同じコマンドで作る branch・$( )・変数) は、HEAD から作るものとみなす
      revs+=("${r}")
    fi
  done
  if ((dirty)); then
    for d in "${dests[@]}"; do
      job_reset
      job_label="git push"
      job_dir=${dir}
      set_dest "${d}"
      job_blocks+=("押す commit (同じコマンドの前の方のコマンドが、押す commit や branch を変えうるので、hook が走る時点では確かめられない)")
      check_job "${l_mode}"
    done
    return 0
  fi
  ((${#revs[@]} > 0)) || return 0
  [[ -z ${dest_remote} ]] || excl+=("--remotes=${dest_remote}")
  # 押すものが無ければ、公開範囲を引かない
  [[ -n $(git_in rev-list --max-count=1 "${revs[@]}" --not "${excl[@]}" --) ]] || return 0
  for d in "${dests[@]}"; do
    job_reset
    set_dest "${d}"
    if [[ ${job_dest} == github ]]; then
      visibility "${dir}" "${job_target}"
    else
      gl_visibility "${job_ghost}" "${job_gpath}" "${job_scheme}"
    fi
    [[ ${vis} != PRIVATE && ${vis} != INTERNAL ]] || continue
    if ((! computed)); then
      push_commits "${dir}" "${dest_remote}" "${revs[@]}"
      saved=("${job_commits[@]}")
      saved_over=${job_over}
      computed=1
    fi
    job_reset
    job_label="git push"
    job_dir=${dir}
    set_dest "${d}"
    job_commits=("${saved[@]}")
    job_over=${saved_over}
    check_job "${l_mode}"
  done
}

# --- 単純コマンドを見る

# skip_opts <値を取るオプション (| で区切る)>: 配列 w (dynamic scope) の頭のオプションを外す (値を取るものは値も)
skip_opts() {
  local takes="|$1|"
  while ((${#w[@]} > 0)); do
    case ${w[0]} in
      --)
        w=("${w[@]:1}")
        return
        ;;
      -?*)
        if [[ ${takes} == *"|${w[0]}|"* ]]; then
          w=("${w[@]:2}")
        else
          w=("${w[@]:1}")
        fi
        ;;
      *) return ;;
    esac
  done
}

# mode_of <PJP_PUBLIC_VOCAB の値>: 通す口の値 (skip・allow のほかは空)
mode_of() {
  case $1 in
    skip | allow) printf '%s' "$1" ;;
  esac
}

# rescan <dir> <段> <文字列>: bash -c などに文字列で渡したものを読み直す。頭の VAR=値 (通す口・GH_REPO・GH_HOST・GITLAB_HOST) は中にも
# 効かせる (simple の local の l_mode・env_repo・env_host・env_glhost を dynamic scope で読む)
inh_mode=""
inh_repo=${GH_REPO:-}
inh_host=${GH_HOST:-}
inh_glhost=${GITLAB_HOST:-}
rescan() {
  local s_mode=${inh_mode} s_repo=${inh_repo} s_host=${inh_host} s_glhost=${inh_glhost}
  inh_mode=${l_mode}
  inh_repo=${env_repo}
  inh_host=${env_host}
  inh_glhost=${env_glhost}
  scan_command "$1" "$(($2 + 1))" "$3"
  inh_mode=${s_mode}
  inh_repo=${s_repo}
  inh_host=${s_host}
  inh_glhost=${s_glhost}
}

# simple <dir> <段> <P|-> <stdin> <stdout の書き先> <語>…: 単純コマンドを 1 つ見る。cd なら next_dir に行き先を入れ、出力 (パイプの先の
# stdin・> f の中身) が分かれば out_text・out_known に入れる
simple() {
  local dir=$1 depth=$2 pipe=$3 stdin=$4 outf=$5 a
  shift 5
  local -a w=("$@") assigns=()
  local l_mode=${inh_mode} env_repo=${inh_repo} env_host=${inh_host} env_glhost=${inh_glhost} in_text="" in_known=0 i guard=0
  case ${stdin} in
    H*)
      in_text=${stdin:1}
      in_known=1
      ;;
    F*)
      if read_file "${dir}" "${stdin:1}"; then
        in_text=${file_text}
        in_known=1
      fi
      ;;
    *)
      if [[ ${pipe} == P ]]; then
        in_text=${last_out}
        in_known=${last_known}
      fi
      ;;
  esac

  # 頭の VAR=値 と予約語
  while ((${#w[@]} > 0)); do
    case ${w[0]} in
      PJP_PUBLIC_VOCAB=*) l_mode=$(mode_of "${w[0]#*=}") ;;
      GH_REPO=*) env_repo=${w[0]#*=} ;;
      GH_HOST=*) env_host=${w[0]#*=} ;;
      GITLAB_HOST=*) env_glhost=${w[0]#*=} ;;
      '!' | '{' | '}' | if | then | else | elif | do | while | until) ;;
      for | case | select | function | 'fi' | 'done' | 'esac' | '[[' | '[') return 0 ;;
      *=*)
        [[ ${w[0]%%=*} =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || break
        assigns+=("${w[0]}")
        ;;
      *) break ;;
    esac
    w=("${w[@]:1}")
  done
  if ((${#w[@]} == 0)); then
    # 代入だけの単純コマンドは、後ろの "$NAME" のために覚える
    remember "${assigns[@]}"
    return 0
  fi

  # 包むコマンドを外す。中に文字列で渡すものは読み直す
  while ((${#w[@]} > 0 && guard++ < 16)); do
    case ${w[0]##*/} in
      cd | pushd)
        next_dir=$(join_dir "${dir}" "${w[${#w[@]} - 1]}")
        ((${#w[@]} > 1)) || next_dir=${HOME}
        return 0
        ;;
      export)
        remember "${w[@]:1}"
        return 0
        ;;
      env)
        w=("${w[@]:1}")
        while ((${#w[@]} > 0)); do
          case ${w[0]} in
            -S | --split-string)
              rescan "${dir}" "${depth}" "${w[*]:1}"
              return 0
              ;;
            --split-string=*)
              rescan "${dir}" "${depth}" "${w[0]#*=} ${w[*]:1}"
              return 0
              ;;
            -S?*)
              rescan "${dir}" "${depth}" "${w[0]:2} ${w[*]:1}"
              return 0
              ;;
            -u | --unset | -C | --chdir) w=("${w[@]:2}") ;;
            PJP_PUBLIC_VOCAB=* | GH_REPO=* | GH_HOST=* | GITLAB_HOST=*)
              case ${w[0]} in
                PJP_PUBLIC_VOCAB=*) l_mode=$(mode_of "${w[0]#*=}") ;;
                GH_REPO=*) env_repo=${w[0]#*=} ;;
                GH_HOST=*) env_host=${w[0]#*=} ;;
                GITLAB_HOST=*) env_glhost=${w[0]#*=} ;;
              esac
              w=("${w[@]:1}")
              ;;
            -* | *=*) w=("${w[@]:1}") ;;
            *) break ;;
          esac
        done
        ;;
      sudo | doas)
        w=("${w[@]:1}")
        skip_opts '-u|-g|-h|-p|-C|-D|-r|-t|-U|-T|-R'
        while ((${#w[@]} > 0)) && [[ ${w[0]} == *=* && ${w[0]%%=*} =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]]; do
          case ${w[0]} in
            PJP_PUBLIC_VOCAB=*) l_mode=$(mode_of "${w[0]#*=}") ;;
            GH_REPO=*) env_repo=${w[0]#*=} ;;
            GH_HOST=*) env_host=${w[0]#*=} ;;
            GITLAB_HOST=*) env_glhost=${w[0]#*=} ;;
          esac
          w=("${w[@]:1}")
        done
        ;;
      exec)
        w=("${w[@]:1}")
        skip_opts '-a'
        ;;
      command | builtin)
        [[ ${w[1]-} == -v || ${w[1]-} == -V ]] && return 0
        w=("${w[@]:1}")
        skip_opts ''
        ;;
      nohup | setsid | unbuffer | chronic | time)
        w=("${w[@]:1}")
        skip_opts ''
        ;;
      nice)
        w=("${w[@]:1}")
        skip_opts '-n|--adjustment'
        ;;
      ionice)
        w=("${w[@]:1}")
        skip_opts '-c|-n|--class|--classdata'
        ;;
      stdbuf)
        w=("${w[@]:1}")
        skip_opts '-i|-o|-e|--input|--output|--error'
        ;;
      timeout)
        w=("${w[@]:1}")
        skip_opts '-s|-k|--signal|--kill-after'
        w=("${w[@]:1}")
        ;;
      xargs)
        w=("${w[@]:1}")
        skip_opts '-I|-n|-P|-L|-d|-E|-s|-a|--max-args|--max-procs|--max-lines|--delimiter|--eof|--max-chars|--arg-file'
        ;;
      watch)
        w=("${w[@]:1}")
        skip_opts '-n|--interval|-q|--equexit'
        rescan "${dir}" "${depth}" "${w[*]}"
        return 0
        ;;
      flock)
        # -c は lock のファイルの後ろにも置ける (flock FILE -c CMD)
        for ((i = 1; i < ${#w[@]}; i++)); do
          if [[ ${w[i]} == -c || ${w[i]} == --command ]]; then
            rescan "${dir}" "${depth}" "${w[i + 1]-}"
            return 0
          fi
        done
        w=("${w[@]:1}")
        skip_opts '-w|-E|--timeout|--conflict-exit-code'
        w=("${w[@]:1}")
        ;;
      bash | sh | zsh | dash | ksh | fish)
        for ((i = 1; i < ${#w[@]}; i++)); do
          case ${w[i]} in
            -o | +o | -O | +O) i=$((i + 1)) ;;
            -*)
              if [[ ${w[i]} =~ ^-[A-Za-z]*c[A-Za-z]*$ ]]; then
                rescan "${dir}" "${depth}" "${w[i + 1]-}"
                return 0
              fi
              ;;
            *)
              # script のファイルの中は読めない
              mark_dirty
              return 0
              ;;
          esac
        done
        # -c も script のファイルも無い shell (bash <<EOF・bash -s・cat … | bash) は stdin を読む
        ((in_known)) && rescan "${dir}" "${depth}" "${in_text}"
        return 0
        ;;
      eval)
        rescan "${dir}" "${depth}" "${w[*]:1}"
        return 0
        ;;
      su | runuser | script)
        for ((i = 1; i < ${#w[@]}; i++)); do
          case ${w[i]} in
            -c | --command)
              rescan "${dir}" "${depth}" "${w[i + 1]-}"
              return 0
              ;;
            --command=*)
              rescan "${dir}" "${depth}" "${w[i]#*=}"
              return 0
              ;;
          esac
        done
        mark_dirty
        return 0
        ;;
      nix-shell)
        for ((i = 1; i < ${#w[@]}; i++)); do
          if [[ ${w[i]} == --run || ${w[i]} == --command ]]; then
            rescan "${dir}" "${depth}" "${w[i + 1]-}"
            return 0
          fi
        done
        break
        ;;
      nix)
        if [[ ${w[1]-} == develop || ${w[1]-} == shell ]]; then
          for ((i = 2; i < ${#w[@]}; i++)); do
            if [[ ${w[i]} == -c || ${w[i]} == --command ]]; then
              w=("${w[@]:i+1}")
              continue 2
            fi
          done
        fi
        break
        ;;
      mise)
        if [[ ${w[1]-} == exec || ${w[1]-} == x ]]; then
          for ((i = 2; i < ${#w[@]}; i++)); do
            if [[ ${w[i]} == -- ]]; then
              w=("${w[@]:i+1}")
              continue 2
            fi
          done
        fi
        break
        ;;
      *) break ;;
    esac
  done
  ((${#w[@]} > 0)) || return 0

  # 読むだけと分かっているコマンドのほかは、後ろの単純コマンドの読むファイルと押す commit を変えうる (cmd_dirty → mark_dirty)
  cmd_dirty=0
  case ${w[0]##*/} in
    git) git_cmd "${dir}" "${w[@]:1}" ;;
    gh) gh_main "${dir}" "${w[@]:1}" ;;
    glab) glab_main "${dir}" "${w[@]:1}" ;;
    cat)
      if ((${#w[@]} == 1)) || [[ ${w[1]} == - ]]; then
        out_text=${in_text}
        out_known=${in_known}
      elif read_file "${dir}" "${w[1]}"; then
        out_text=${file_text}
        out_known=1
      fi
      ;;
    echo | printf)
      out_text=${w[*]:1}
      out_known=1
      ;;
    tee)
      out_text=${in_text}
      out_known=${in_known}
      for a in "${w[@]:1}"; do
        [[ ${a} == -* ]] || remember_write "${dir}" "${a}" "${in_known}" "${in_text}"
      done
      ;;
    sed)
      for a in "${w[@]:1}"; do
        [[ ${a} != --in-place* && ! ${a} =~ ^-[A-Za-z]*i ]] || cmd_dirty=1
      done
      ;;
    awk | gawk | mawk)
      for a in "${w[@]:1}"; do
        [[ ${a} != -i* && ${a} != --include* ]] || cmd_dirty=1
      done
      ;;
    sort)
      for a in "${w[@]:1}"; do
        [[ ${a} != -o* && ${a} != --output* ]] || cmd_dirty=1
      done
      ;;
    yq)
      for a in "${w[@]:1}"; do
        [[ ${a} != -i* && ${a} != --inplace* ]] || cmd_dirty=1
      done
      ;;
    # dotfiles-ref.LINT.IfChange(harmless)
    true | false | : | test | '[' | ls | pwd | grep | egrep | fgrep | rg | head | tail | wc | uniq | cut | tr | jq | date | sleep | \
      basename | dirname | realpath | readlink | which | type | hash | mkdir | diff | cmp | comm | column | fold | nl | od | \
      sha256sum | shasum | md5sum | base64 | stat | file | du | df | printenv | id | whoami | hostname | uname | seq | expr | set | \
      shopt | unset | local | declare | typeset | read | wait | trap) ;;
    # dotfiles-ref.LINT.ThenChange(win/runner/src/hooks/guard/vocab.rs:harmless)
    *) cmd_dirty=1 ;;
  esac
  ((! cmd_dirty)) || mark_dirty
  [[ -z ${outf} ]] || remember_write "${dir}" "${outf}" "${out_known}" "${out_text}"
  return 0
}

# scan_command <dir> <段> <コマンドの文字列>: 単純コマンドを順に見る。cd は後ろの単純コマンドの dir に効かせる
scan_command() {
  local dir=$1 depth=$2
  local -a rec
  ((depth <= 3)) || return 0
  pick_awk
  (($(byte_len "$3") <= lex_limit)) || return 0
  last_out=""
  last_known=0
  while IFS=$'\037' read -r -d $'\036' -a rec; do
    next_dir=""
    out_text=""
    out_known=0
    if ((${#rec[@]} > 3)); then
      simple "${dir}" "${depth}" "${rec[0]}" "${rec[1]}" "${rec[2]}" "${rec[@]:3}"
    fi
    [[ -z ${next_dir} ]] || dir=${next_dir}
    last_out=${out_text}
    last_known=${out_known}
  done < <(split_commands "$3")
}

# 長いコマンドの中の git … push と、gh・glab の出すコマンドを探す awk。; & | を改行にしてから 1 行ずつ見る (bash の =~ で長い 1 行を
# 見ると、git の多い行で長さの二乗の時間がかかる)。語の端は ASCII で決める (LC_ALL=C)。見つけたら終了コード 0
read -r -d '' long_scan <<'SCAN' || true
/(^|[^[:alnum:]_.-])git[[:space:]]+(.*[[:space:]])?push([[:space:]]|$)/ { f = 1 }
/(^|[^[:alnum:]_.-])(gh[[:space:]]+(pr|issue|release|api|repo)|glab[[:space:]]+(mr|issue))([[:space:]]|$)/ { f = 1 }
END { exit !f }
SCAN

# long_command <KB>: 読む長さを超えたコマンドは中を読まず、git … push か gh・glab の出すコマンドの字があれば止める (dir の repo が
# private・internal なら通す)。allow でだけ通す
long_command() {
  local name desc
  [[ ${cmd} == *PJP_PUBLIC_VOCAB=allow* ]] && return 0
  printf '%s' "${cmd}" | tr ';&|' '\n' | LC_ALL=C "${awk_bin}" "${long_scan}" || return 0
  visibility "${cwd}" ""
  case ${vis} in
    PRIVATE | INTERNAL) return 0 ;;
  esac
  name=${vis_name:-$(first_slug "${cwd}")}
  name=${name:-この dir の repo}
  if [[ ${vis} == PUBLIC ]]; then
    desc="public な repo"
  else
    desc="公開範囲を確かめられない: ${vis_why}"
  fi
  block_sections+=("コマンドの文字 → ${name} (${desc}):"$'\n'"- コマンドが長すぎて ($1 KB。中を読むのは $((lex_limit / 1024)) KB まで) 中を読めない")
  add_fix long
}

# --- 止める

emit() {
  local msg s skip_env=PJP_PUBLIC_VOCAB=skip allow_env=PJP_PUBLIC_VOCAB=allow
  local who="指揮役から任された子の会話なら、聞く文を書いて止まり、指揮役に"
  if ((${#hit_sections[@]} + ${#block_sections[@]} > 0)); then
    msg="[public-vocab-guard] "
    if ((${#hit_sections[@]} > 0)); then
      msg+="public な repo へ出すものに、禁止語の一覧 (${deny_list}) の語が入っているので止めた。語はここに書かない (会話のログに残さないため)。"
    fi
    if ((${#block_sections[@]} > 0)); then
      msg+="public な repo へ出すものを、この hook では確かめきれないので止めた。"
    fi
    for s in "${hit_sections[@]}" "${block_sections[@]}"; do
      msg+=$'\n\n'"${s}"
    done
    msg+=$'\n\n'"直し方:"
    if ((${#hit_sections[@]} > 0)); then
      msg+=$'\n'"- 当たった所を開き、語を一般的な語や架空の語に替える。commit なら書き直してから (直前の commit は git commit --amend、"
      msg+="前の commit は git rebase) push し直す。タイトル・本文なら直した文で打ち直す"
      msg+=$'\n'"- 当たった語を、返答・commit・PR・チケットに書き写さない"
    fi
    if [[ " ${fixes[*]} " == *" long "* ]]; then
      msg+=$'\n'"- PR などの本文はファイルに書いて --body-file で渡し、push は別のコマンドで打つ (短いコマンドなら、中を読んで確かめる)"
    fi
    if [[ " ${fixes[*]} " == *" over "* ]]; then
      msg+=$'\n'"- 押す commit をまとめて減らすか、範囲に分けて push する (skill の CLI の check・mark は数を限らない)"
    fi
    if [[ " ${fixes[*]} " == *" unread "* ]]; then
      msg+=$'\n'"- 同じコマンドの前の方で commit を作る・branch や HEAD を動かす・ファイルを書き換えるコマンド (読むだけと分からないもの) が"
      msg+="あるときは、それを先に打ち、push・gh・glab は分けて打つ (hook が走る時点では、押す commit や本文の中身がまだ決まっていない)。"
      msg+="本文はファイルに書いてから、別のコマンドで --body-file で渡す"
    fi
    if [[ " ${fixes[*]} " == *" s1fail "* ]]; then
      msg+=$'\n'"- git log が落ちるわけ (shallow な clone・壊れた object など) を確かめる"
    fi
    msg+=$'\n'"- ユーザーが確かめずに出してよい (禁止語も出してよい) と明示したときだけ、コマンドの頭に ${allow_env} を付けて打ち直す"
    msg+=" (自分の判断では付けない)"
  else
    msg="[public-vocab-guard] public な repo へ、public 語彙の検査の印が無いものを出そうとしたので止めた。"
    for s in "${need_sections[@]}"; do
      msg+=$'\n\n'"${s}"
    done
    msg+=$'\n\n'"どうするか:"
    if [[ " ${fixes[*]} " == *" nofile "* ]]; then
      msg+=$'\n'"- 読めないファイルは検査できない。検査の前に、パスを直すか、glob や変数を使わずに 1 つずつ名前を書いて打ち直す"
    fi
    if [[ " ${fixes[*]} " == *" vis "* ]]; then
      msg+=$'\n'"- 公開範囲を確かめられない行き先は、public とみて検査する。わけ (上の見出し) が時間切れや通信の失敗なら、検査の前に打ち直す (private と分かれば、検査なしで通る)"
    fi
    if [[ " ${fixes[*]} " == *" check "* ]]; then
      msg+=$'\n'"- 検査するかを聞かずに、skill pjp-public-vocab-check の手順で検査する (subagent が差分・commit の message・画像・本文を読む)。"
      msg+="怪しい語や画像が無ければ、印を付けて、同じコマンドを打ち直す"
      msg+=$'\n'"- 怪しい語や画像が見つかったら (読み切れないものも)、ユーザーに (${who}) 見せて、直すか出してよいかを聞く"
      msg+=$'\n'"- 検査を飛ばすのは、ユーザーが今回はしないと言ったときだけ。コマンドの頭に ${skip_env} を付けて打ち直す (自分の判断では付けない。"
      msg+="禁止語の一覧との突き合わせは skip でも流す)"
      if [[ " ${fixes[*]} " == *" text "* ]]; then
        msg+=$'\n'"- 本文はファイルに書いて --body-file で渡すと、skill がそのファイルを確かめて印を付けられる"
      fi
      msg+=$'\n'"- public な repo への push は、不要な細かい push を避け、commit を手元に積んで PR を出すとき (と CI やレビューの直しを出すとき) にまとめて押す"
      msg+=" (印の無い push のたびに、検査の時間と費用がかかる。重いテストの全体は、CI で同じものが走るなら手元で流さず CI に任せ、語彙・秘密の確かめは各 push の前に毎回手元で行う)"
    fi
    if [[ " ${fixes[*]} " == *" ask "* ]]; then
      msg+=$'\n'"- 「いつも聞く」の項目は、検査しても印を付けられない。ユーザーに (${who}) 出してよいかを聞き、よいと言われたときだけ、"
      msg+="コマンドの頭に ${skip_env} を付けて打ち直す (自分の判断では付けない。skip は検査も飛ばすので、ほかの項目の検査は先に済ませる)"
    fi
  fi
  if ((s1_skipped)); then
    msg+=$'\n\n'"禁止語の一覧が無いので、1 段目 (決まった語の突き合わせ) は飛ばした (探した所: $(tried_text))。"
  fi
  if [[ ${marks_state} == bad ]]; then
    msg+=$'\n\n'"印のファイル ($(marks_file)) を読めないので、印は無いものとして扱った。このままでは検査しても通らないので、先に読み書きできるように直す。"
  fi
  jq -cn --arg r "${msg}" \
    '{hookSpecificOutput: {hookEventName: "PreToolUse", permissionDecision: "deny", permissionDecisionReason: $r}}' || true
}

# --- CLI

# default_remote <dir>: 今の branch を引数なしで push したときの押す先の remote の名前 (branch.<今>.pushRemote → remote.pushDefault →
# branch.<今>.remote → origin)
default_remote() {
  local cur r=""
  cur=$(git -C "$1" symbolic-ref -q --short HEAD 2>/dev/null </dev/null) || cur=""
  [[ -z ${cur} ]] || r=$(git -C "$1" config --get "branch.${cur}.pushRemote" 2>/dev/null </dev/null)
  [[ -n ${r} ]] || r=$(git -C "$1" config --get remote.pushDefault 2>/dev/null </dev/null)
  [[ -n ${r} || -z ${cur} ]] || r=$(git -C "$1" config --get "branch.${cur}.remote" 2>/dev/null </dev/null)
  printf '%s' "${r:-origin}"
}

cli_usage() {
  cat <<'EOF'
public-vocab-guard.sh check|mark [--dir <repo>] [--text <文>]… [--text-file <f>]… [--file <f>]… [<rev>…]

  check  禁止語の一覧の突き合わせ (1 段目) と、項目ごとの印の有無を出す。当たりがあれば終了コード 1
  mark   当たりが無ければ、commit・文・ファイルに印 (AI の検査で確かめた印) を付ける。当たりがあれば付けずに 1

  <rev>… は git rev-list に渡す (origin/main..HEAD・--no-walk <40 桁>… など)。何も渡さなければ、今の branch の push 先の
  remote の追跡 ref から辿れない commit (HEAD --not --remotes=<push 先>)。
  --text-file は文 (末尾の改行は鍵に入らない)、--file はバイトのままのファイル (release の asset・gh api の --input)。
EOF
}

cli_main() {
  local sub=${1-} dir=. ti=0 tfi=0 fi_=0 line sha subj n_hit=0 rc i f now tmp total
  local -a revs=() new=() lines=()
  shift || true
  case ${sub} in
    check | mark) ;;
    -h | --help | help)
      cli_usage
      return 0
      ;;
    *)
      cli_usage >&2
      return 2
      ;;
  esac
  cwd=${PWD}
  job_reset
  while (($# > 0)); do
    case $1 in
      --dir)
        dir=${2-}
        shift 2 || shift
        ;;
      --dir=*)
        dir=${1#*=}
        shift
        ;;
      --text)
        ti=$((ti + 1))
        add_text "--text の ${ti} 個目" "${2-}"
        shift 2 || shift
        ;;
      --text-file)
        if ! read_file "${PWD}" "${2-}"; then
          echo "読めない: ${2-}" >&2
          return 2
        fi
        tfi=$((tfi + 1))
        add_text "--text-file の ${tfi} 個目" "${file_text}"
        shift 2
        ;;
      --file)
        f=$(abs_path "${PWD}" "${2-}")
        if [[ ! -f ${f} || ! -r ${f} ]]; then
          echo "読めない: ${2-}" >&2
          return 2
        fi
        fi_=$((fi_ + 1))
        add_file "--file の ${fi_} 個目" "${f}"
        shift 2
        ;;
      *)
        revs+=("$1")
        shift
        ;;
    esac
  done
  if ((${#revs[@]} == 0 && ${#job_texts[@]} == 0 && ${#job_files[@]} == 0)); then
    revs=(HEAD --not "--remotes=$(default_remote "${dir}")")
  fi
  job_dir=${dir}
  if ((${#revs[@]} > 0)); then
    if ! git -C "${dir}" rev-parse --git-dir &>/dev/null; then
      echo "git の repo ではない: ${dir}" >&2
      return 2
    fi
    if ! line=$(git -C "${dir}" rev-list "${revs[@]}" -- 2>&1 </dev/null); then
      echo "git rev-list が落ちた: ${line}" >&2
      return 2
    fi
    [[ -z ${line} ]] || mapfile -t job_commits <<<"${line}"
  fi
  pick_awk
  find_deny_list
  # 出力の形 (行の頭の字と、空白で区切った欄) は変えない契約 (印の組の先が、この形で取り出す)。Windows の写しも同じ試験で同じ形に守る
  # dotfiles-ref.LINT.IfChange(cli-output)
  if [[ -n ${deny_list} ]]; then
    echo "一覧: ${deny_list} (語 ${deny_count} 個)"
  else
    echo "一覧: なし (探した所: $(tried_text))"
  fi
  run_stage1
  if [[ -z ${deny_list} ]]; then
    echo "1 段目: 飛ばした (一覧が無い)"
  elif [[ -n ${s1_fail} ]]; then
    echo "1 段目: 流せなかった (${s1_fail})"
    return 2
  elif [[ -n ${s1_out} ]]; then
    n_hit=$(hit_lines "${s1_out}" 100000 | grep -c '^- ')
    echo "1 段目: 当たり ${n_hit} 件"
    hit_lines "${s1_out}" 100
    echo
  else
    echo "1 段目: 当たりなし"
  fi
  load_marks
  rc=0
  if ((${#job_commits[@]} > 0)); then
    while IFS= read -r line; do
      [[ -n ${line} ]] || continue
      sha=${line%% *}
      subj=${line#* }
      # 1 段目に当たったときは件名を出さない (件名に語が入っていることがある)
      ((n_hit == 0)) || subj=""
      if [[ -n ${marked["commit ${sha}"]+x} ]]; then
        lines+=("済 commit ${sha}${subj:+ ${subj}}")
      else
        lines+=("未 commit ${sha}${subj:+ ${subj}}")
        new+=("commit ${sha}")
      fi
    done < <(commit_subjects "${dir}" "${job_commits[@]}")
  fi
  for ((i = 0; i < ${#job_texts[@]}; i++)); do
    if ! text_key "${job_texts[i]}" || [[ -z ${key_out} ]]; then
      echo "SHA-256 を出す道具 (sha256sum・shasum) が無い" >&2
      return 2
    fi
    if [[ -n ${marked["text ${key_out}"]+x} ]]; then
      lines+=("済 text ${key_out} ${job_tlabels[i]}")
    else
      lines+=("未 text ${key_out} ${job_tlabels[i]}")
      new+=("text ${key_out}")
    fi
  done
  for ((i = 0; i < ${#job_files[@]}; i++)); do
    if ! file_key "${job_files[i]}" || [[ -z ${key_out} ]]; then
      echo "SHA-256 を出す道具 (sha256sum・shasum) が無い" >&2
      return 2
    fi
    if [[ -n ${marked["file ${key_out}"]+x} ]]; then
      lines+=("済 file ${key_out} ${job_flabels[i]}")
    else
      lines+=("未 file ${key_out} ${job_flabels[i]}")
      new+=("file ${key_out}")
    fi
  done
  echo "印 ($(marks_file)):"
  printf '%s\n' "${lines[@]}"
  # dotfiles-ref.LINT.ThenChange(nix/files/claude/skills/pjp-public-vocab-check/SKILL.md:cli-output)
  if [[ ${sub} == check ]]; then
    ((n_hit == 0)) || return 1
    return 0
  fi
  if ((n_hit > 0)); then
    echo "1 段目の当たりがあるので、印を付けなかった"
    return 1
  fi
  f=$(marks_file)
  if ((${#new[@]} > 0)); then
    now=$(date +%s)
    if ! mkdir -p -- "${f%/*}" || ! printf "%s ${now}\n" "${new[@]}" >>"${f}"; then
      echo "印を書けない: ${f}" >&2
      return 2
    fi
    total=$(wc -l <"${f}")
    if ((total > 5000)) && tmp=$(mktemp "${f}.XXXXXX"); then
      tail -n 4000 -- "${f}" >"${tmp}" && mv -f -- "${tmp}" "${f}"
    fi
  fi
  echo "印を付けた: ${#new[@]} 個 (済みのものは除く)"
  return 0
}

if (($# > 0)); then
  cli_main "$@"
  exit $?
fi

# --- hook (cmd と cwd は、頭の前段が読んである)

pick_awk
cmd_bytes=$(byte_len "${cmd}")
if ((cmd_bytes > lex_limit)); then
  long_command "$(((cmd_bytes + 1023) / 1024))"
else
  scan_command "${cwd}" 0 "${cmd}"
fi
((${#hit_sections[@]} + ${#block_sections[@]} + ${#need_sections[@]} == 0)) || emit
exit 0
