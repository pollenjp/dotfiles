---
name: pjp-dotfiles-ref-review
description: >-
  この repo (dotfiles) で PR を出す前 (gh pr create・gh pr ready の前) と、review を頼まれたときに使う。diff で変えた名前の
  参照元 (呼ぶ側) と、文字で結ばれた所 (言語をまたぐ label・環境変数・欄、雛形と配った写し、README と skill に同じことを
  書いた所、版の固定) を rg と LSP で洗い、同じ diff で直したかを確かめ、終えたら HEAD に印を付ける
  (印の無い HEAD では hook が gh pr create・gh pr ready を止める)。
---

# pjp-dotfiles-ref-review

PR の diff が、参照元 (呼ぶ側) と文字で結ばれた所を置き去りにしていないかを確かめる。参照元はコメントの一覧に頼らず、その都度 rg と
LSP で引く。決まりの正本は AGENTS.md の「変える前に参照元を洗う」「コメント」「review」の段で、この skill は review のときの手順を持つ。

## どこを探すか

文字で結ばれた所と探し方の表は、AGENTS.md の「変える前に参照元を洗う」の段にある。3. と 6. でその表を開いて引く。

## 手順

repo の root で流す。比べる起点は、毎回 `origin/main` と書く (shell の変数は、コマンドを打つたびに消えることがある。空の
変数で比べると、何も見ずに通ってしまう)。

1. **範囲を決める。** commit していない変更があれば、先に commit する (印は commit に付く)。`origin/main` が古ければ、先に
   `git fetch origin main` を打つ

   ```sh
   git diff --stat origin/main...HEAD
   ```

2. **変えた名前を拾う。** `git diff origin/main...HEAD` の `-` 行と `+` 行から、名前・意味・形を変えたものを並べる
   - 関数・型・定数・欄・enum の値・ファイルのパス・設定のキー・環境変数・CLI の引数・記録の欄・人向けの文
   - この repo で多いもの: hc の label (`pjp.*`)・runner の手順の名前・skill の名前と節の名前・固定した版・Windows の
     `%USERPROFILE%` の下のパス・状態ファイルの欄
   - 消したものと、同じ名前のまま意味 (単位・既定値・順序・空の扱い) を変えたものも入れる
   - 足しただけのものは 3. と 4. を飛ばし、6. (新しい結合) だけを見る
3. **参照元を洗う。** 名前ごとに、次の 3 つで引く (どれか 1 つで済ませない)
   - rg: `rg -n --hidden -g '!.git' -F '<名前>' .` (語の一部に当たりすぎるなら `-w`。末尾の `.` を省くと、標準入力を待って止まる)
   - LSP の参照 (find references・呼び出し階層): Rust の 4 つの workspace (`nix/pkgs/pjp-tools`・`win/runner`・
     `nix/pkgs/agent-selector`・`nix/pkgs/pjp-ghq-pull`) は、LSP の道具があれば rust-analyzer の参照で引く (Claude Code は
     code intelligence の plugin の findReferences・incomingCalls)。Nix・PowerShell・shell・JS・Go・Python は、この repo に LSP の
     用意が無いので rg で引き、7. の test で確かめる。LSP を引けない agent は、Rust も rg で引き、その workspace の
     `cargo clippy --locked --all-targets` で消した名前・変えた引数の build の誤りを拾う (Go は 7. の `check-go.sh`)
   - 文字で結ばれた所は、名前でなく書き出す文字で引く (AGENTS.md の「どこを探すか」の探す字)
4. **同じ diff で直したかを見る。** 参照元ごとに「直した / 直さなくてよい (わけ) / 直していない」を付ける。直していないものは
   「直すべき所」に入れる
5. **参照元を並べたコメントが増えていないかを見る。** `+` 行で、呼ぶ側を並べたコメント (「〜から呼ばれる」「used by」
   「〜で使う」「〜が読む」と名前を並べたもの) を探す。あれば、消すか、呼ばれる側の事実 (契約・なぜこの形か・変えたら何が
   変わるか) に書き換えるよう「直すべき所」に入れる
6. **新しい結合が守られているかを見る。** この diff で新しく文字で結んだ所 (別の program・別の言語が読む欄・キー・文、雛形の
   写し、README と skill の両方に書いた手順や表) があれば、1 つの源から生成 > 両方を読む test (見本の fixture) > 印 のどれかで
   守ったかを見る。守っていなければ「直すべき所」に入れる。印は `<name>.LINT.IfChange(<塊の名前>)` と
   `<name>.LINT.ThenChange(<パス>:<塊の名前>, …)` で、組の塊は互いを指す (md・html は `<!-- … -->` に書く)。`<name>` は
   `.claude/skills/pjp-dotfiles-ref-review/scripts/cmd/check_ifchange/main.go` の `Name` (空なら、この skill の名前)。文の中では
   `<name>` の置き字のまま書く
7. **機械で確かめる。** 印の検査はいつも流し、ほかは触った所の分だけを流す (どれも CI と同じもの)。全部をまとめて流す重いものは、
   手元で流さず CI に任せ、落ちたら、落ちた所だけを手元で再現して直す。nix の重い check は、ふだんの PR では流れず、merge の後の main で
   流れる (先に見る手は `nix/README.md` の「CI」)。下のコマンドと CI がずれていたら、`.github/workflows/` の方が正。Go の無い PC では、
   印の検査は CI の `ref-review` に任せる

   ```sh
   # いつも: 印の書き方と、片方だけの変更 (CI の ref-review)
   go -C .claude/skills/pjp-dotfiles-ref-review/scripts tool check_ifchange --base origin/main
   # Go の module (git が追う go.mod の全部。CI の go。道具は mise が入れる)
   ./nix/scripts/check-go.sh
   # nix/: 触った所の flake の check を、名前で 1 本ずつ (全部と home の build・activate は、CI の nix の check。手元なら nix/scripts/verify.sh)
   nix build --no-link -L './nix#checks.x86_64-linux.<check の名前>'
   # nix/ の *.nix・*.sh と、テスト・skill の決まり (CI の nix の lint)
   nix develop ./nix --command nixfmt --check <変えた .nix>
   nix develop ./nix --command shfmt -d <変えた .sh>
   nix develop ./nix --command shellcheck <変えた .sh>
   ./nix/scripts/check-test-headers.sh
   nix develop ./nix --command ./nix/scripts/check-test-grep-q.sh
   nix develop ./nix --command ./nix/scripts/check-claude-frontmatter.sh
   ./nix/scripts/check-skill-dir-refs.sh
   ./nix/scripts/check-skill-docs.sh
   # win/ の PowerShell (CI の nix の win-ps-tests)
   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/<dir>/<名前>.Tests.ps1
   # win/runner と、それが突き合わせる元は、触った所の試験だけ (全部は CI の win-runner。Nix・bash・Go の版との突き合わせは
   # DOTFILES_WIN_NIX_PARITY=1・DOTFILES_WIN_BASH_PARITY=1・DOTFILES_WIN_GO_PARITY=1)
   cargo test --locked --manifest-path win/runner/Cargo.toml -- <試験の名前の一部>…
   # nix/pkgs/pjp-tools (CI の nix の check の pjp-tools-test・pjp-tools-lint)
   nix build --no-link -L './nix#checks.x86_64-linux.pjp-tools-test' './nix#checks.x86_64-linux.pjp-tools-lint'
   # win/herdr-app の mod (CI の pjp-spaces)
   node --test win/herdr-app/*.test.mjs
   ```

8. **出す。** 下の形の表と、直すべき所を返す
9. **印を付ける。** 直すべき所が無ければ付ける。直したら commit し、その HEAD で 1. から流し直してから付ける

   ```sh
   go -C .claude/skills/pjp-dotfiles-ref-review/scripts tool pr_gate mark --note "<確かめた結果を 1 行>"
   ```

   Go の無い Windows では、dotfiles の runner が配る hook の exe で同じ印を付ける (Git Bash は
   `"$USERPROFILE/.claude/hooks/dotfiles-claude.exe" ref-review mark --note "<…>"`、PowerShell は
   `& "$env:USERPROFILE\.claude\hooks\dotfiles-claude.exe" ref-review mark --note "<…>"`。`status` で印があるかを見る)

## 出す形

| 変えた名前 | 種類 | 参照元 (引き方) | 同じ diff で | メモ |
| --- | --- | --- | --- | --- |
| `parse_order` | 関数の引数 | `src/a.rs:10`・`tests/b.rs:22` (rg・LSP) | 直した | |
| label の値 `stop` | 言語をまたぐ文字 | `win/x/main.js:40` (rg `'"stop"'`) | 直していない | 読む側の表に無い |

直すべき所:

- `win/x/main.js:40`: `stop` を読む枝が無い

## 印と hook

- 印は `pr_gate mark` が、git の中 (`git rev-parse --git-common-dir` の下の `ref-review/pjp-dotfiles-ref-review/`) に HEAD の
  SHA ごとに書く。repo には入らない。今の HEAD に印があるかは `pr_gate status` で見る
- 印の無い HEAD で `gh pr create`・`gh pr new`・`gh pr ready` を打つと、hook が止める (`--head <branch>`・`gh pr ready <branch>`
  は、その branch の commit の印を見る)。hook は Claude Code・Antigravity・Codex CLI に登録してあり (`.claude/settings.json`・
  `.agents/hooks.json`・`.codex/hooks.json`。書き直すのは `pr_gate hook-config --agent <agent> --write <file>`)、`go` が動かない PC では黙って
  通す。Windows では dotfiles の runner が配る hook の exe も、同じ印で止める
<!-- dotfiles-ref.LINT.IfChange(skip) -->
- 確かめの要らない PR (名前も、印の塊の中も、ほかの program が読む文も変えないもの。誤字の直しだけなど) は、コマンドの頭に
  `REF_REVIEW_SKIP='<わけ>'` (PowerShell では `$env:REF_REVIEW_SKIP='<わけ>';`) を付けて打ち、わけを PR の本文にも書く。版を
  上げるだけの PR は、版を写した所 (README の表・workflow など) があるので流す
<!-- dotfiles-ref.LINT.ThenChange(AGENTS.md:skip) -->
- `scripts/` は、公開の skill 置き場 agent-skills の `pjp-ref-review-builder` の雛形 (`assets/review-skill/scripts/`) の写し。雛形が直ったら
  `cmd/*/main.go` を写し直し、`check_ifchange` の `Name` だけを戻す (`go.mod` の `go` の行と、`*_test.go` はこの repo のもの)。`pr_gate` の
  `main.go` が変わったら、Windows の写し (`win/runner/src/hooks/ref_review/`) も見て `PORTED_SHA256` を新しくする (違えば win-runner の試験が落ちる)
