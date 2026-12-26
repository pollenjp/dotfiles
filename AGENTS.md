# このリポジトリで作業するときの指示

## 設計の文書は dotfiles-private に書く

この repo は **public**。設計の文書は、ここに置かず private な dotfiles-private (`pollenjp/dotfiles-private`) の
`docs/` に書く。設計のやり取り (依頼の原文・問いと答え・検討した案・レビューの指摘) を public な repo に出さないため。

| 文書 | 置き場 (dotfiles-private の中) |
| --- | --- |
| spec (superpowers の brainstorming) | `docs/superpowers/specs/YYYY-MM-DD-<topic>-design.md` |
| 実装計画 (superpowers の writing-plans) | `docs/superpowers/plans/YYYY-MM-DD-<feature>.md` |
| ADR とその textbook・図 | `docs/adr/<番号>_<題>_<時刻>JST/` (番号・名前・書き方は dotfiles-private の `docs/adr/README.md`) |

- superpowers の skill が既定の置き場 (この repo の `docs/superpowers/`) を言っても、上の表に書く (ユーザーの指定)
- `$(ghq root)/github.com/pollenjp/dotfiles-private` の clone から worktree を切り、branch で書いて PR を出す
  (clone が無ければ `ghq get pollenjp/dotfiles-private`)。取れなければ書かずにユーザーに伝える (この repo には置かない)
- 文書の PR は dotfiles-private に出し、この repo の PR より先か同時に merge する
- 指揮役から依頼を受けた子の会話でも、dotfiles-private への文書の commit・PR はこの作業の一部として自分でやる
  (書くかどうかは指揮役に聞かない。ADR の番号は指揮役に聞く。報告には書く)
- コードのコメントや README の「ADR NNN」は、dotfiles-private の `docs/adr/` の ADR を指す
- この repo の `docs/` に書こうとすると hook (`nix/files/claude/hooks/docs-guard.sh` および agy / codex アダプタ) が止め、
  CI の `lint` も `docs/` があれば落ちる。シェル等で書いて回り込まない

## この repo の PR・commit に書くもの

PR のタイトル・本文と commit の message は public に残る。

- 書く: 変えたこと・確かめたこと・反映の仕方と、文書の場所 (`dotfiles-private の docs/superpowers/specs/….md` のように
  パスで。dotfiles-private の PR の番号・URL・commit の SHA は書かない)
- 書かない: 依頼の原文・問いと答え・検討した案と捨てた理由・自分で決めたこと・レビューの指摘と直さずに残したこと。
  これらは dotfiles-private の PR の本文と ADR に書く (ユーザーへの報告では、自分で決めたことをいつもどおり並べる)
- PR のレビューへの返事は短く、事実だけにする (経緯は dotfiles-private の文書へ)
- `CHANGELOG.md` は版上げの PR だけで書く (`VERSION`・`nix/lib/version.nix`・`CHANGELOG.md` の 3 ファイルのみ)。機能・修正の PR では
  書き換えず、反映の要る変更なら PR の本文に「反映のときにすること」を書く (並行する PR の競合を防ぐ)。アップグレード時に通常の apply
  以外の追加・手動手順が要る変更では、あわせて `migrations/<YYYYMMDD>-<slug>.md` を追加する (版上げ PR では `migrations/*.md` を
  触らない。版番号の基準・版を切る手順・migration の形式は `migrations/README.md`)

## 変える前に参照元を洗う

- 名前 (関数・型・定数・欄・キー・パス・環境変数・hc の label・runner の手順の名前・skill と節の名前・見出し・人向けの文) を
  変える・消す・意味を変える前に、参照元 (呼ぶ側) をその都度引く。rg と LSP の参照 (find references) の両方で引き、コメントの
  一覧は当てにしない (この repo は一覧を書かない)
- rg は `rg -n --hidden -g '!.git' -F '<字>' .` の形で打つ (`--hidden` が無いと `.github/`・`.claude/`・`.agents/` を見ない。
  末尾の `.` が無いと agent の shell では標準入力を待って止まる。語の一部に当たりすぎるなら `-w`)
- この repo は Nix・Rust (`win/runner`・`nix/pkgs/pjp-tools` など)・PowerShell (`win/`)・shell・JS (`win/herdr-app/mods/`) を
  またいで同じ名前や値を持ち、README と skill にも同じことを書く。名前で探しても出ない、文字で結ばれた所は、書き出す文字でも
  引く。どこを探すか (探す字を上の形の rg に渡す):

  | 結合 | この repo の例 (書く側 → 読む側) | 探す字 |
  | --- | --- | --- |
  | hc の label の名前と値 | `pjp mark`・`pjp child new` (`nix/pkgs/pjp-tools/crates/pjp-hc-child`) → herdr-app の mod の `marks.js`・hook の jq (`nix/files/claude/hooks/`) | `pjp.<名前>` と、値 (`hub`・`child` など) |
  | JSON の欄 (状態のファイル・panel・hook の入出力) | Nix の module が書く `~/.local/state/dotfiles/*.json`・`pjp hub` の panel の JSON → hook・runner・mod の JS | `"<欄>"` と、jq の形の `.<欄>` |
  | 環境変数 | Nix の module・PowerShell・runner・`.github/workflows/` → script・Rust (`env::var`・`option_env!`) | 変数の名前 (`-w`) |
  | 道具と設定グループのキー | `nix/lib/groups.nix` → `nix/scripts/bootstrap-*.sh` の `# tool:` の行・runner の `Gate::Tool` | キー |
  | 固定した版 | `win/*/Install-*.ps1` の `-Version`・`nix/pkgs/*/default.nix` の `version`・`rust-toolchain.toml` → `win/README.md` の「今は」と道具の表・`.github/workflows/`・`pjp-dotfiles-deps` の表 | 版の字 |
  | 文書の見出し | README・skill の references の見出し → コードと文書の「… の「<見出し>」」と `#anchor` のリンク | `「<見出し>」` と anchor の字 |
  | CLI のサブコマンドと引数 | Rust の `USAGE` と振り分け (`pjp …`・`dotfiles …`) → skill の手順・ハブの雛形の hook の command・`deps.toml` | `pjp <サブコマンド>`・引数の名前 |
  | 雛形と配った写し | ハブの雛形 (`nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/`) → `pjp hub init` が書くハブのファイル・skill `pjp-hc-hub` の説明 | 雛形の文の一部 |
  | README と skill・指示書に同じことを書いた所 | `nix/README.md`・`win/README.md` の表と手順 ↔ `nix/files/claude/skills/` の SKILL.md と references・`nix/files/agents/` の指示書 | 段の要の文 |
  | workflow の `paths:` と test が読むファイル | test (`win/runner/tests`・`nix/pkgs/pjp-tools`) が読む repo のファイル → `.github/workflows/*.yml` の `paths:` (push と pull_request の 2 か所) | 読むファイルのパス |
  | 人向けの文を別の program が読む | `win/*/Install-*.ps1` の締めの行 → runner、hook の文 → test | 文の一部 |

- 見つけた参照元は同じ PR で直す。直さないなら、わけを残す (書く所は上の「この repo の PR・commit に書くもの」)

## skill と共通指示を書くとき

- その host で要る文だけを配る。host の状態で要らない手順・例外は、実行時に分岐させず `@host` の条件ブロックで render の時に落とし、
  どの host の文も前より長くしない (書き方と確かめ方は `nix/files/claude/skills/README.md` の「host で要る文だけを配る」)

## コメント

- 参照元 (呼ぶ側) の一覧をコメントに書かない。参照元は増えるたびに古くなり、機械で確かめられず、古い一覧は一覧の外を見落とさせる
  (無いより悪い)。前からある一覧は、触ったときに呼ばれる側の事実に書き換える
- コメントには、呼ばれる側の事実を書く: 契約 (入力・出力・不変条件)・なぜこの形か・変えたら何が変わるか
- grep で見えない結合は、コメント (「〜と揃える」) でなく機械で守る。選ぶ順: 1 つの源から生成 > 両方を読む test (見本の fixture) > 印
  (`<name>.LINT.IfChange(<塊の名前>)` と `<name>.LINT.ThenChange(<パス>:<塊の名前>, …)`。`<name>` は
  `.claude/skills/pjp-dotfiles-ref-review/scripts/cmd/check_ifchange/main.go` の `Name`)
- 印は行の頭のコメントに書き (md・html は `<!-- … -->`)、塊の名前を必ず付け、組の塊は互いを指す。印を説明する文と例では、頭の名前を
  `<name>` の置き字のまま書く (本当の名前で書くと、検査が印として読む)

## review

- PR を出す前 (`gh pr create`・`gh pr ready` の前) に、repo の skill `pjp-dotfiles-ref-review` の手順
  (`.claude/skills/pjp-dotfiles-ref-review/SKILL.md`) を流す。skill を読み込めない agent も、そのファイルを読んで同じ手順を流す
- 手順の最後に、確かめた HEAD に印を付ける (`go -C .claude/skills/pjp-dotfiles-ref-review/scripts tool pr_gate mark`。Go の
  無い Windows では、skill の 9. の `dotfiles-claude.exe ref-review mark`)。印の無い HEAD で `gh pr create`・`gh pr ready` を打つと、
  hook (Claude Code・Antigravity・Codex CLI。Windows は `dotfiles-claude.exe` なども) が止める
<!-- dotfiles-ref.LINT.IfChange(skip) -->
- 確かめの要らない PR (名前も、印の塊の中も、ほかの program が読む文も変えないもの。誤字の直しだけなど) は、コマンドの頭に
  `REF_REVIEW_SKIP='<わけ>'` (PowerShell では `$env:REF_REVIEW_SKIP='<わけ>';`) を付けて打ち、わけを PR の本文に書く。版を上げる
  だけの PR は、版を写した所があるので流す
<!-- dotfiles-ref.LINT.ThenChange(.claude/skills/pjp-dotfiles-ref-review/SKILL.md:skip) -->
- 印の塊の片方だけを変えた PR は、CI の `ref-review` が止める。片方だけでよいわけがあれば、commit の message の行の頭に
  `NO_IFTTT=<わけ>` を書く
