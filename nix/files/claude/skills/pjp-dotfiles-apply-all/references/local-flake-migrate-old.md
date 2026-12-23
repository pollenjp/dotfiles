# 前の版の雛形にだけある形を移す (`local-flake-migrate.md` の続き)

`local-flake-migrate.md` の「手元の flake に前の版の形が残っているとき」の表で当たった節だけを読む。`<m>`・作業場所・compare・確認の形は
そちらのとおり。

## 段階 3 の雛形へ移すとき (local の塊が消える)

dotfiles の ADR 027 (段階 3) で、雛形は「このマシンだけの設定」(`local`) を持たなくなった
(`homeConfigurations = dotfiles.homeConfigurations // privateHosts // { … }`)。元の雛形が `local` を持つ版 (ADR 007〜026) なら:

| 手元の `local` | prepare の結果 | すること |
| --- | --- | --- |
| 雛形の既定のまま (登録の仕上げで値を外した PC など) | 衝突なく、`local` の塊が消える | compare して確認へ |
| 値がある (`notion.profile = "work"` など) | 塊ごと衝突として残る (黙って消えない) | 値の行き先を決めてから、衝突は今の雛形の側 (`local` の無い形) を採る |

値の行き先は、推奨と理由を添えてユーザーに聞く。

- **dotfiles-private を読める PC**: 登録する (pjp-dotfiles-register-host)。登録したファイルに値を書く。既に登録してあれば、そのファイルに
  同じ値があるかを確かめる (無ければ登録を直す)
- **読めない PC**: `tmp` (このマシンだけのホスト) の `mkHome` へ移す。`dotfiles.claude.X` は `claude.X`、`dotfiles.wsl.X` は `wsl.X`、
  `dotfiles.onePassword.X` は `onePassword.X`、ほかの `dotfiles.*` と dotfiles の外の行 (`programs.*`) は `modules` へ。雛形の `tmp` の例
  (コメント) に形がある。`tmp` が無かった PC で足すと、setup の既定の対象ホストが `tmp` になる (compare の「setup が拾うホストの並び」が
  変わって 1。意図した違い)

compare の読み方 (この移し方で出るもの):

- 型のホスト (登録簿の `<user>@<system>`) は `local` が当たらなくなるので、`local` に値があった PC では「違う」と出る (`config.dotfiles の
  違い` に、その値が `→ 既定` で並ぶ)。値を登録か `tmp` へ移したなら、setup の対象でない型の違いは受け入れてよい (`--accept-changes`)
- 本体の Dev Tracker の既定は false になった。`local` の `devTracker.enable = false` は既定と同じなので、型のホストの drvPath は変わらない
- 段階 3 の前の setup は推測していた。移したら `~/dotfiles/setup --which-host` で対象ホストを確かめる (決まらなければ止まって選べる道を出す)

## グループの既定が minimum に替わった版へ移すとき

dotfiles の ADR 109 で、設定グループは道具の集合 (`minimum`・`all`) になり、グループを書かないホストの既定が `personal` (Claude Code
一式・herdr・herdr-core・claude-skills・cc-pages・`~/h`・ntn・git の名前とメール) から `minimum` (switch の無い基本の道具と、証明書の束・
掃除だけ) に替わった。雛形の `tmp` の例も、`group = "minimum";` と道具の行を書く形になった (雛形の版の印が変わる)。

- 本体を新しくした時点で、グループを書いていない手元の `tmp` は `minimum` に縮む (雛形を移すかどうかによらない)。compare は旧い flake と
  移した flake を同じ (新しい) 本体で比べるので、この縮みは「違い」に出ない。移す前に、手元の `tmp` がグループを書いているかを見る
- 今の道具を保つなら、手元の `tmp` に `group = "minimum";` と、前の既定で入っていた道具の行を書く (雛形の `tmp` の例と同じ行。本体の
  `nix/README.md` の「設定グループ」の「前のグループから移す」)。書く前と後の要約 (本体の `nix/scripts/private-host.sh summary`) を見せて、
  入る道具が前と同じかをユーザーと確かめる
- `group = "personal"`・`"company"`・`"client"` を書いた `tmp` は、評価が止まる (案内が出る)。同じく `group = "minimum";` と道具の行に
  書き直す
- 前の版の `setup-local-flake.sh --initial` が書いた `initial` (グループを書いていない。登録の途中の PC) も `minimum` に縮む。initial の
  ほかに手で足した値の無い雛形なので、値を移さずに `~/dotfiles/setup-local-flake.sh --force --initial` で今の `initial` に作り直す
- 縮んだ後は、`~/.claude/skills/` の skill (このファイルも) が世代から外れていることがある。そのときは本体の
  `nix/files/claude/skills/pjp-dotfiles-apply-all/references/local-flake-migrate.md` を読んで進める

## 旧 herdr の行を外した版へ移すとき

旧 herdr (WSL の herdr の TUI と、そのハブ・子の仕組み) をやめた版で、雛形の `tmp` の例と `--initial` の `initial` の塊から
`dotfiles.herdr.enable`・`dotfiles.herdr.hub.enable` の行を外した (雛形の版の印が変わる)。本体は、やめた switch
(`dotfiles.herdr.enable`・`dotfiles.devTracker.inbox.enable`) を書いても評価を止めず、書いたホストに「はやめました」の警告を出す。

- 手元の `tmp`・`initial` がこの 2 行を書いていれば、移すときに消す (雛形の側の削除なので、手で足した値として残さない)。
  `devTracker.inbox.enable` を書いていれば、それも消す
- `dotfiles.herdr.hub.enable` は Linux の setup と home-manager が読まない (Windows の runner はホストの値の `[tools] herdrHub` を読む) ので、
  消しても入るものは変わらない。ただし `group.json` の `herdrHub` は option の値を写すので、minimum のホストで `true` の行を消すと
  `false` になり、compare は違い (1) を出す (違うのはその 1 字だけ。それで正しい)。`dotfiles.herdr.enable`・`devTracker.inbox.enable` の
  行は今の本体では何も入れないので、消しても compare は変わらない
