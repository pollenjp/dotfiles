# 公開の自作 skill (3 エージェント共通正本)

ここに置いたディレクトリを共通正本として、3 エージェント（Claude Code・Antigravity・Codex CLI）向けに
エージェント別の実体ファイルへビルド展開して配置する。

- `claude`: `~/.claude/skills/<名前>/`
- `agy`: `~/.gemini/config/skills/<名前>/`
- `codex`: `~/.codex/skills/<名前>/`

> ⚠️ **このリポジトリは public。** 業務固有の手順・社内の名前・個人的な文脈を含むものは
> ここではなく [`pollenjp/agent-skills-private`](https://github.com/pollenjp/agent-skills-private)（旧 `pollenjp/claude-skills`、private）へ置く。
> 配置は `nix/scripts/bootstrap-{claude,agy,codex}-skills.sh`（Windows は `win/runner`）が行う（詳細は `nix/README.md`）。

ここに置くのは、dotfiles の道具（`setup`・hc とハブの道具 `nix/pkgs/pjp-tools`・ハブの雛形・herdr-app の mod・1Password の
wrapper）と一緒に直す skill だけ。**どの環境でも使える skill は public な
[`pollenjp/agent-skills`](https://github.com/pollenjp/agent-skills) に置く**（Claude Code の plugin `pjp` としても配る。図の
`pjp-drawio`・`pjp-plantuml`・`pjp-d3js`、`pjp-dep-tools`・`pjp-dep-release-age`・`pjp-gh-pr-create`・`pjp-gh-repo-create`・
`pjp-repo-multi-agent` はそちらに移した）。dotfiles のマシンには、setup の手順 `bootstrap-agent-skills`
（`nix/scripts/bootstrap-agent-skills.sh`。Windows は runner の手順 `claude-agent-skills`・`agy-agent-skills`・`codex-agent-skills`）が
agent-skills の clone から、ここと同じ render（名前・`@SKILL_DIR@`・条件ブロック・`pjp-targets`）で配る。ここと agent-skills・
agent-skills-private に同じ名前の skill を置かない（置くと agent-skills の方は配られず、setup が知らせる。agent-skills が前に置いた名前を
ここに足し直すと、その写しに当たって switch が先に止まる。`nix/README.md` の「公開の skill 置き場 (agent-skills)」）。

Linux で公開 skill を配置しているのは `nix/home/modules/{claude,agy,codex}.nix`。**このディレクトリを `readDir` して
サブディレクトリを自動列挙する**ので、skill を足すときに `.nix` を編集する必要はない。

> このファイル自体はディレクトリを git 管理下に残すために置いてある。
> `readDir` はディレクトリのみを拾うので、配置対象にはならない。

## 命名: `pjp-` で始める

**自作 skill の名前は `pjp-` で始める**（`pjp-drawio` `pjp-plantuml` など）。
ディレクトリ名と `SKILL.md` の `name` の両方。

`~/.claude/skills/` には Anthropic 配信・このリポジトリ・`agent-skills`・`claude-skills`・
パッケージ同梱（下の「パッケージ同梱の skill」）の 5 系統が同じ名前空間で並ぶ。
prefix が無いと、`/skills` の一覧やセッション冒頭の skill 一覧を見ても
**どれが自分のものか判らない**。配信物は増減するので、
「今ぶつかっていないこと」を確認しても将来ぶつかる（`dataviz` `run` `init` など、
一般名詞は取られていくと思っておく）。prefix を付けておけば衝突しない。

こちらは `nix/scripts/check-claude-frontmatter.sh`（下の「skill の追加」）が検査する。
`agent-skills`（public）・`claude-skills`（private）側も同じ規約で、あちらはそれぞれの `scripts/lint.sh` が検査する。

> agent / command も同じ名前空間の問題を持つので、足すときは `pjp-` を付ける。
> command は `/pjp-<名前>` で呼ぶことになる。

## skill の追加

```
nix/files/claude/skills/pjp-<名前>/SKILL.md
```

`SKILL.md` には YAML frontmatter が要る。

```markdown
---
name: pjp-my-skill
description: >-
  いつ使うかを書く。Claude はここを読んで起動を判断するので、
  「何をするか」より「どういう時に使うか」を具体的に書く
---

# pjp-my-skill

本文。手順や規約をここに書く。
```

複数行の `description` は `>-` の block scalar で書く。素の複数行の文字列（今ある skill はこの形）は、値に「: 」が
入ると YAML として読めなくなり、「 #」から先（続きの行の頭の `#` も）はコメントとして黙って消える。frontmatter の中には
`---` を書かない（Claude Code は値の途中の `---` でも、そこで frontmatter が終わったと読む）。

`references/` のファイルと `pjp-env.txt` は配置先へ展開・コピーされる。
`scripts/`・`assets/`・`flake.nix` 等の実行ファイル・大物アセットは配置先へコピーせず、
`SKILL.md` や `references/**/*.md` の中から `@SKILL_DIR@/...` で正本ディレクトリを参照する
（ビルド時に `@SKILL_DIR@` がその skill の正本絶対パスへ置換される）。

### 3 エージェント向けの条件分岐と対象指定

1. **対象エージェントの絞り込み (`metadata.pjp-targets`)**:
   省略時は `claude agy codex` の全エージェントへ配置される。特定のエージェント専用にしたい場合だけ
   `metadata:` の下に 2 字下げの 1 行で `pjp-targets: claude` のように書く（空白区切り）。
2. **薄い条件ブロック (`<!-- @agent: ... -->`)**:
   `SKILL.md` と `references/**/*.md` では、fenced code block（```` ``` ```` / `~~~`）の外側に
   `<!-- @agent: claude -->` / `<!-- @elif-agent: agy codex -->` / `<!-- @else -->` / `<!-- @end -->`
   を書いてエージェント別の文面を出し分けられる。fenced code block 内はリテラルとして素通しされる。
   ホストの値で出し分けるときは `<!-- @host: <条件> -->` / `<!-- @host: !<条件> -->` で始め、`<!-- @else -->` /
   `<!-- @end -->` で閉じる（条件は 1 つ。`onePassword`（1Password を使うか）・`privateSkills`（agent-skills-private の skill を配るか）・
   `devTracker`（Dev Tracker を使うか）・`videoAutoStart`（解説動画を答えを待たずに作り始めるか）のどれか。Linux は
   `dotfiles.<条件>.enable`（videoAutoStart は `dotfiles.agents.videoOffer.autoStart.enable`）、Windows はホストの値の `[tools]` の同じ
   名前（videoAutoStart はいつも off）。値が読めないときは onePassword だけ on）。条件で中身が全部消えた `references/` の `.md` は、
   その host に置かない（前に置いたものは消す）。private な正本から配るときだけ出す文は `<!-- @private -->` で
   始め、`<!-- @else -->`（public な写しで出す文）/ `<!-- @end -->` で閉じる（private な skill の置き場 agent-skills-private の配り方は
   private、ここ（dotfiles）と agent-skills の配り方は public）。`@agent`・`@host`・`@private` のブロックは自由に入れ子にでき、
   `@elif-agent` は一番内側が `@agent` のときだけ、`@else` は各ブロックに 1 回だけ書ける。
   frontmatter の `description:` の折り返しの中にも、字下げして書ける（行の頭の空白は読み飛ばす）。共通指示
   （`nix/files/agents/INSTRUCTIONS.md`）にも書ける。使いどころは下の「host で要る文だけを配る」。
   ほかのファイルの中身を入れるときは、1 行で `<!-- @include: <相対パス> -->` と書く（今のファイルの dir からの相対パス。中にも
   全部のディレクティブが効き、ブロックと fenced code block は入れたファイルの中で閉じる。出ない枝の `@include` は読まない。skill の
   dir の外（`..`・symlink で出る・絶対パス）・循環・8 段より深い入れ子・fence を開いたまま終わるファイルは落ちる。skill の dir は
   上へたどって `SKILL.md` のある dir で、git の work tree の頭より上はたどらない。rule の root は rule の dir）。
   render は全部 `pjp render`（`nix/pkgs/pjp-tools/crates/pjp-render`。Linux の setup の `nix/scripts/agent-render.sh`・home-manager の
   build・Windows の runner が同じ 1 つの実装を使う）。書き方の細部は crate の頭（`src/lib.rs`）。
3. **正本ディレクトリ参照 (`@SKILL_DIR@`)**:
   `SKILL.md` と `references/**/*.md` 内の `@SKILL_DIR@`（fenced code block 内も含む）は、
   正本ディレクトリの絶対パス（`/` 区切り・末尾 `/` なし）へ展開される。`~/.claude/skills/<名前>` を直書きしない。
   写さないディレクトリ（`scripts/`・`assets/`・`tests/` など、skill の直下の `references/` でないディレクトリ）の中を
   `assets/panel/` や `scripts/x.sh` のような相対パスで書かない。配り先には無いので、Claude が開こうとして落ちる
   （Linux の home-manager の配り方も Windows の runner も同じ）。文の中で名前を出すだけの所も
   `@SKILL_DIR@/scripts/x.sh` と書く。`nix/scripts/check-skill-dir-refs.sh` が CI の `lint` ジョブで見つけて落とす。
   見ないのは skill の直下のファイル（`flake.nix`・`package.json` など。repo で直す手順の中で書くことが多い）で、
   配り先で開く・写すときは同じく `@SKILL_DIR@/flake.nix` と書く。

4. **public な写しを作る skill (`metadata.pjp-public-export`)**:
   private な正本（agent-skills-private）から、public にしてよい部分だけの写しを agent-skills へ作る skill は、`metadata:` の下に
   2 字下げの 1 行で `pjp-public-export: true` と書く。写しは `pjp render export-public --src <private の skill の dir> --dest
   <public の skill の dir>` で作る（`@private` と `onePassword` のほかの `@host` を畳み、`@agent` 系・`@host: onePassword`・
   `@SKILL_DIR@` はそのまま残し、出る枝の `@include` の中身を入れる。印の行は写しから外し、頭に「Generated by pjp render export-public」の
   印を入れる。`scripts/` などは写す。写す元は、private な repo の git が追うファイルと、ignore に当たらない新しいファイル（git の
   外なら dir の全部）で、一番上の `tests/`・skill の直下の `.pjp-export-ignore` に書いた pattern に当たるもの・dotenv（`.env`・`.env.*`。
   見本の `.env.example` は写す）は写さない。出る枝の `@include` で中身を入れられるのは skill の dir の中の写す元だけで、写さないファイル・
   git が ignore するファイル・skill の dir の外のファイルを読むと落ちる。写しの dir の、今回出さないファイル
   （前に写して後から ignore に足したものも）は消し、`tests/`・dotenv・public の repo の git が ignore する手元のファイルは残す。写しの dir の
   中の symlink の dir・`SKILL.md` の無い dir の消すファイルがあると、何も書かずに落ちる）。
   この印がある skill は、agent-skills に同じ名前があっても、setup（`bootstrap-agent-skills`）と runner（`*-agent-skills`）が警告を
   出さずに private の正本を配る（意図した両持ち）。

5. **自分では呼ばない skill (`disable-model-invocation: true`)**:
   frontmatter の一番上の段の `disable-model-invocation: true` は Claude Code だけが読む（ユーザーが `/<名前>` と打ったときだけ動く）。
   Codex CLI 向けには、`pjp render` が skill の `agents/openai.yaml`（`policy.allow_implicit_invocation: false`。暗黙には呼ばず、
   `$<名前>` で名指ししたときだけ使う）を書く（Linux の home-manager と setup。条件ブロックを展開する前の正本の行で読むので、この行は
   条件ブロックの中に書かない）。agy には同じ働きの項目が無いので、agy にも配るなら description と本文の頭に
   `<!-- @agent: agy -->` の枝で、ユーザーが名指ししたときだけ使うと書き足す（`pjp-dotfiles-apply-all` が例）。agy に要らなければ
   `pjp-targets` から agy を外す。`nix/scripts/check-claude-frontmatter.sh` が、agy の枝の無いものを落とす（agent-skills-private の
   `scripts/lint.sh` と同じ観点）。
### 太らせない

- 経緯（いつ・誰が・前はどうだったか・確かめた記録）は commit・チケット・ADR に残し、skill に書かない
- まれな失敗の手は、初めから `references/` に置く。`SKILL.md` には、どの場面で読むかの 1 行だけを足す
- `description` には起動のきっかけだけを書き、中身の要約を足さない
- その skill や道具を直す人の手順は、`SKILL.md` に書かない（使う会話が毎回読むことになる）

`pjp render lint <見る dir>…` が、太ったものと、切れた見出しの参照（「`SKILL.md` の「<見出し>」」などと書いた先に、その見出しが無い。
先が 1 つに決まらなければ警告まで）を見つける。`description` は 450 字を超えると警告・600 字で誤り（pack の入口 `pjp-pack-*` は 350 字で警告）、`SKILL.md` は 12 KB で警告・
20 KB で誤り（どちらも、全部のエージェントと条件で展開した中で一番大きいもの）。警告だけなら終了コードは 0。この repo で
見る所は `nix/scripts/check-skill-docs.sh` に並べてあり、CI の `lint` ジョブもそれを流す。誤りの境を超えたまま残すなら、
`<skill> <SKILL.md か description> <大きさ>` を 1 行に 1 つ書いた表を作り、その script で `--over <表>` を渡して、わけを PR に書く
（今は残しているものが無いので、表は無い）。

### host で要る文だけを配る

skill と共通指示は、その host で要る文だけを配る。host の状態（道具の switch）で要らない手順・例外・説明は、実行時に控えを
読ませて分岐させず、`@host` の条件ブロックで render の時に落とす。両方の host の文を 1 つにまとめて「〜の host では…」と
書き足すと、どの host でも文が膨らむ（`pjp-secrets` は 1Password の無い host の分を足して 455 行が 517 行になり、出し分けて
455 行と 61 行になった）。

- 片方の host の文は、その host の読み手にだけ向けて書く（もう片方の host の話や見分け方を書かない）
- 出し分けたら、どの host の文も前より長くなっていないかを、配る形で比べる（`--host` は on の条件の名前を空白で並べ、全部 off なら `''`。
  組み合わせ全部は `pjp render host-features --all`）

  ```sh
  f=nix/files/claude/skills/<名前>/SKILL.md; r='bash nix/scripts/agent-render.sh render --agent claude --visibility public'
  git show origin/main:"$f" | $r --host onePassword - | wc -lc               # 前
  pjp render host-features --all | while IFS= read -r h; do printf '[%s] ' "$h"; $r --host "$h" "$f" | wc -lc; done   # 組み合わせごと
  ```

- 条件の名前を足すとき: render の実装は pjp-render の 1 つ（`Host` の `FEATURES` と値の読み書き。`nix/pkgs/pjp-tools/crates/pjp-render`）。
  ほかに値を渡す所（`nix/lib/agent-render.nix` の `hostFeatures`・`hostOf`、`host-features` が読む状態のファイル（`Host::from_state`）、
  runner の `agent_render::host_of`）を直し、試験（pjp-render の試験・`nix/tests/agent-render-host.nix`・`claude_parity.rs` の
  `render_host_matches_nix`）を広げる。全部の組み合わせで展開して確かめる所（`pjp render check`・`check-claude-frontmatter.sh`）は
  `host-features --all` から組み合わせを読むので、直さなくてよい

追加したら（frontmatter を直したときも）、frontmatter と条件ブロック・`@SKILL_DIR@` の参照を確かめてから適用する。

```sh
./nix/scripts/check-claude-frontmatter.sh   # repo の root で。yq が無ければ nix/ の devShell に入り直す
./nix/scripts/check-skill-dir-refs.sh       # 写さないディレクトリを相対パスで指していないか (bash と grep だけ)
./nix/scripts/check-skill-docs.sh           # 太り直していないか・名前で指した見出しが切れていないか
home-manager switch --flake ~/dotfiles#<host>
```

frontmatter が YAML として読めなくても、Claude Code はエラーを出さない（素の複数行の `description` が読めないと
frontmatter を空として扱い、`description` の代わりに本文の最初の行が一覧に出て、いつ使う skill かが Claude に伝わらない）。
`check-claude-frontmatter.sh` は
CI の `lint` ジョブでも流れ、壊れた frontmatter・`name` とディレクトリ名の食い違い・`pjp-` で始まらない名前などで
落ちる（何を見るかは script の先頭と `nix/README.md` の「frontmatter を確かめる」）。

## pack に入れる (`metadata` の `pjp-pack`)

話題に入ったときだけ使う skill は、話題ごとの組（pack）に入れる。pack の skill は Claude の skill の一覧で名前だけになり
（`setup --update` の `bootstrap-claude-skill-overrides` が `~/.claude/settings.json` の `skillOverrides` に `"name-only"` を
書く）、その pack の入口の skill（`pjp-pack-<pack>`。`claude-skills` にある目録）を読んだ Claude が、名前を指して呼ぶ。
一覧の枠（context の 1%）を、どの会話でも要る skill に残すため（`nix/README.md` の「skill の一覧を枠に収める」）。

```markdown
---
name: pjp-plantuml
description: >-
  PlantUML で図を描く・直す・書き出すときに使う。…
metadata:
  pjp-pack: diagram
---
```

話題をまたいで使う skill は、pack の名前を空白で区切って並べ、複数の pack に入れる。先頭が主の pack（下の例は
`claude-skills` の `pjp-docs-to-notion` の形で、主は notion）。

```yaml
metadata:
  pjp-pack: notion docs
```

- pack は `diagram`（図）・`video`（動画）・`notion`（Notion）・`machine`（マシン）・`repo`（repo の手入れ）・
  `browser`（ブラウザ）・`lang`（言語・道具ごとの好み）・`docs`（文書）・`hc`（herdr-app と hc のハブ）。入口は `claude-skills` の
  `skills/pjp-pack-<pack>/`（`hc` の入口 `pjp-pack-hc` は、入る skill が全部公開なのでこの repo のここにある）
- 書く形は上の 1 通り（`metadata:` の下に字下げした `pjp-pack: <pack> [<pack>…]` の 1 行）。列（`[notion, docs]`）にせず、
  同じ名前を 2 度書かない。bootstrap は yq の無いマシンでも動くよう、この形だけを読む。`check-claude-frontmatter.sh` が、
  ほかの形と pack の名前でない値・重なりを落とす
- 書いた pack のどれかに入口があれば、一覧で名前だけになる。どの pack にも入口が無い skill は説明つきのまま残る（bootstrap が
  警告する）
- どの会話でも要る skill と、入口を通らずに効く必要がある skill（依存を入れる前に読む `pjp-dep-release-age`、PR を作る前に
  読む `pjp-gh-pr-create` など）には書かない
- pack に skill を足したら、書いた pack の入口すべての目録（`claude-skills` の `pjp-pack-<pack>`）に載せる。主の pack の入口には
  全部（いつ使うか・使い分け・中身・呼び方・置き場所）を書き、ほかの入口には、その pack から見た使いどころと主の入口への
  案内だけを書く
- pack を足すなら、`claude-skills` の入口と `scripts/lint.sh`、この repo の `check-claude-frontmatter.sh` の `packs` を一緒に直す

## repo の `.claude/skills/` との違い

この repo には、ここ（`nix/files/claude/skills/`）のほかに、repo の root の `.claude/skills/` にも skill を置く。置き場所で、
読む session と配り方が違う。

| | ここ（`nix/files/claude/skills/`） | repo の root の `.claude/skills/` |
| --- | --- | --- |
| 読む session | どの repo の session でも（home-manager が `~/.claude/skills/` へ配る） | この repo の session だけ（Claude Code が project の skill として読む） |
| 配り方 | `home-manager switch` で store の写しを張る | 配らない。checkout のファイルをそのまま読む（switch は要らない） |
| 置くもの | どの repo でも使う手順 | この repo だけの手順と設定（repo の拡張） |
| `metadata` | `pjp-pack`（pack の割り当て） | `pjp-extends`（拡張の印）。`pjp-pack` は書かない |

- 今ある repo の skill は `pjp-dotfiles-deps`（依存の更新の拡張）・`pjp-dotfiles-ref-review`（PR の前の参照元の確かめ）・
  `pjp-agent-models-check`（モデルの選択肢の点検）。`pjp-dotfiles-deps` は、依存の更新の skill（repo の手入れの pack）が、この repo を
  流すときに印（`metadata:` の下に字下げした `pjp-extends: deps` の 1 行）で見つけ、段ごとに節を読む。設定は隣の `deps.toml`
  （[ADR 056](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/056_dep_update_repo_extension_20261115T100845JST/README.md)）。この repo の session では一覧にも出るので、description で入口の依存の更新の skill へ向ける
- 前はここに `pjp-dotfiles-update`・`pjp-dotfiles-win-pin-update` を置いていた。この repo の更新の手順を、どの repo でも読む
  ここに置くと、ほかの repo の session の一覧を埋め、手順と設定が入口の skill と離れて、片方を直すともう片方がずれる
- 名前は同じく `pjp-` で始める。`check-claude-frontmatter.sh` が両方を見る（repo の skill は `pjp-extends` の値と形も）

## script が外部ツールを要求するとき

`scripts/` に置く script が手元に無いツールを要求する場合、用意する手段は
**mise → nix flake → system** の順に検討する（ユーザーレベルの `CLAUDE.md` にも書いてある）。
`pip install` / `npm install -g` / `apt install` で環境へ直接入れない。

こちら側の skill は **store へコピーされる**ので、`claude-skills`（作業クローン）とは形が変わる。

| 依存の性質 | 置き場 |
| --- | --- |
| 常用する / 他からも使う | `nix/home/modules/packages.nix` の `home.packages` |
| その skill でしか使わず、mise で用意できない | `nix/files/claude/skills/pjp-<名前>/flake.nix` + **`flake.lock`** |

今ここに flake を持つ skill は無い（図の skill の flake は、skill と一緒に agent-skills へ移した。lock の更新と `lock-age` の
検査も agent-skills の側）。
前者で済むならその方が単純。skill を消したときにツールも一緒に消えてほしい、
バージョンをこの skill だけで固定したい、といった理由があるときに後者。

### skill 側に flake を持たせる場合

**`flake.lock` を必ず一緒に commit すること。** store は読み取り専用なので、
lock が無いと nix がその場で lock を書こうとして失敗する。

```
error: opening file "/nix/store/....../flake.lock": Permission denied
```

lock を更新するときは素の `nix flake update` を使わない。**公開から 7 日以上経った
revision に限る**遅延が入っており、CI の `lock-age` ジョブが検査している
（`nix/README.md` 「新しすぎる revision を pin しない」）。

```sh
./nix/scripts/flake-lock-age.sh update nix/files/claude/skills/pjp-<名前>
```

> **flake を足したら `.github/workflows/nix.yml` の `lock-age` にも足すこと。**
> 対象はディレクトリの列挙なので、足し忘れると黙って検査から漏れる。

script から devShell へ入り直すときは、**symlink を解決した実体のパス**を渡す。
`~/.claude/skills/<名前>` は store への symlink なので、`$0` をそのまま使うと
flake の位置を見失う。symlink を `path:` へ渡すと、解決先を外部パス扱いされて
こう落ちる。

```
error: access to absolute path '/nix/store/...' is forbidden in pure evaluation mode
```

```sh
# 印を付けて 1 回だけにする (devShell に入っても揃わない場合の無限ループ防止)
if ! command -v <tool> &>/dev/null; then
  if [[ -z ${MY_SKILL_REEXEC:-} ]] && command -v nix &>/dev/null; then
    export MY_SKILL_REEXEC=1
    skill_dir=$(cd -- "$(dirname -- "$(readlink -f -- "$0")")/.." && pwd -P)
    exec nix develop "path:${skill_dir}" --command "$0" "$@"
  fi
  echo "<tool> が見つかりません。nix があれば devShell へ入り直します。" >&2
  exit 1
fi
```

`path:` で読むのは、symlink のためだけではない。この repo のチェックアウト（skill のテストを
流すとき）は git の repo なので、素のパス（`nix develop "${skill_dir}"`）で読むと repo 全体を
`/nix/store` へ写す（作業ツリーが変わるたびに別の写し）。`path:` なら写るのは skill のディレクトリ
だけ（`pjp-dep-tools` の「flake を置く場所」）。

`claude-skills` 側は実ディレクトリなので `readlink` は要らないが、git の作業クローンなので、
素のパスで読むと同じく repo 全体が写る。そちらの `skills/README.md` を参照。

## 環境変数を受け取るとき (`pjp-env.txt`)

skill の script が環境変数を読み、それを「そのマシンで常に効かせる意味がある」（API キー・置き場所・
マシンごとの切り替え）なら、skill のディレクトリに `pjp-env.txt` を置く。`setup --update` の
`bootstrap-local-env` が `~/.claude/skills/*/pjp-env.txt` を集め、`~/.config/pjp/env` の頭の欄に
`# ---- skill: <名前> ----` の節として並べる（[ADR 021](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/021_local_env_header_20261017T224146JST/README.md)、
[`nix/README.md`「一覧の欄」](../../../README.md#一覧の欄-adr-021)）。Windows では runner の手順 `local-env` が、同じ断片を
`%USERPROFILE%\.config\pjp\env` の欄に並べる（Windows で効くのは、pjp がそのファイルから読む変数だけ。
[`win/README.md`「マシンローカルの環境変数」](../../../../win/README.md#マシンローカルの環境変数-configpjpenv)）。

```
<何のための変数か>。取り得る値: <値>。
<名前>=xxxxxx

ここには書かない:
  <名前>  <書くと困る理由>
```

- 素のテキストで書く。setup が各行の頭に `# ` を付けるので、`<名前>=xxxxxx` と書いても欄では
  コメントになる（値が決まっているなら `xxxxxx` の代わりにその値を書く）
- 変数の間は空行で区切る。先頭と末尾の空行は落ちる
- ここに書くと困る変数（常に効くと壊れるもの・1 回だけコマンドの前に付けるもの）は、最後に「ここには書かない」の
  行でまとめる
- 次の行を持つ `pjp-env.txt` は、欄に入らず `setup` が `!!` で知らせる
  - `>>> dotfiles` か `<<< dotfiles` で始まる行（欄の印と同じ頭になる）
  - 行の途中に制御文字（タブを除く）か U+0085・U+2028・U+2029 がある行（Notion の宛先の resolver が、そこで行を分ける）
- devShell・テストが自分で張る変数（`*_REEXEC` など）は載せない
- 文言は skill と一緒に配られる。変数を足す・変える変更では、`pjp-env.txt` も同じ commit で直す

## パッケージ同梱の skill

nixpkgs のパッケージが同梱している skill（`installAgentSkills` が
`share/skills/<pname>/<skill>/` に入れるもの）は、このディレクトリへ写さない。
`nix/home/modules/claude.nix` がパッケージの中を `~/.claude/skills/<skill>` へ直接張る。
今は無い（前は旧 herdr の TUI の herdr だけで、旧 herdr をやめたときに外した）。足すときは:

- 本体（`home.packages`）と同じ derivation を指し、skill の版を CLI の版と揃える
  （`flake.lock` を上げれば一緒に上がる）
- 名前は upstream のまま。`pjp-` は自作の印なので付けない
- 張る元が無くても home-manager は切れた symlink を黙って作るので、在ることを
  flake の checks で確かめる

skill を同梱せず、CLI が手引きを出すだけのパッケージ（今は herdr-core の `hc --skill`）は、
`nix/pkgs/<パッケージ>/` に置いた derivation が build の中でその手引きに frontmatter を足した `SKILL.md` を作り、
`claude.nix` が `~/.claude/skills/<CLI の名前>` へ張る（`nix/pkgs/herdr-core/claude-skill.nix`。frontmatter は隣の
`claude-skill-head.md`）。同梱の skill と同じく、版は CLI と揃い、名前は CLI の名前のまま。確かめるのは
`nix/tests/claude-hc-skill.nix`

## 配置後の構造

`~/.claude/skills/` は **Claude Code 自身が書き換える**ディレクトリなので、
ディレクトリごとではなく skill 単位で symlink している。

```
~/.claude/skills/
├── manifest.json      <- Claude Code 管理
├── pdf/  docx/  ...   <- Claude Code 管理 (Anthropic 配信)
├── <自作>/            <- Nix 管理 (このディレクトリの skill。store への symlink)
├── hc/                <- Nix 管理 (hc --skill から build した dir への symlink)
├── <公開>/            <- agent-skills の作業クローンから実体展開 (bootstrap-agent-skills.sh)
└── <private>/         <- claude-skills の作業クローンから実体展開 (bootstrap-claude-skills.sh)
```

いずれも兄弟として並ぶだけなので衝突しない。

## 注意

- **store 管理なので編集の度に `home-manager switch` が要る。**
  試行錯誤しながら書く場合は、一時的に `~/.claude/skills/` へ直接置いて
  固まってからこちらへ移す方が早い
  （`claude-skills` 側は作業クローンへの symlink なのでこの制約が無い）
- 名前は `pjp-` で始める（上の「命名」）。`~/.claude/skills/` 配下で
  一意にするためと、自分のものを見分けるため
