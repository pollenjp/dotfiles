# 子の運用ルール

<!--
dotfiles の既定。dotfiles apply (Windows) と ~/dotfiles/setup --update (Linux) が ~/.config/pjp/child-rules.md に配る。
- この PC だけの都合 (usage limit の残りなど) は、配られたファイルを直に書き換える。次の子から効き、次の apply でも消えない。ただし、レベルから
  引く model と effort は、下の対応表を直しても替わらない (~/.config/pjp/hub.toml の [levels.<レベル>] に書く)
- 書き換えた後に既定の側も変わると、apply は上書きせずに、差分と 2 つのコマンドを出す。既定を取り込む (--force。手元は退避する) か、
  手元を残す (--accept-local) かを選び、出たコマンドをそのまま打つ
- どの PC でも変えたい決まりは、dotfiles の nix/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md を PR で直す
- 道具が効かせる既定と上限 (CLI・effort・model・アカウント) は、~/.config/pjp/hub.toml の [child] に書く。ここの決まりより先に効く
-->

指揮役 (ハブの会話) が、子に任せる作業ごとに CLI・性能レベル (`model` と `effort`)・アカウント・マシンを選ぶ決まり。

**最優先原則:** 子は既定で**親 (ハブ) と同じ CLI** で立てる (`--cli` を省く)。**effort の名前や上限の違いを理由に、ハブが勝手に別の CLI (例: `agy` から `claude`) へ切り替えない。** 作業の強さは下の CLI 非依存の 4 段階性能レベルで決め、`--level` で渡す。

## 性能レベルと `(model, effort)`

ハブが決めるのは性能レベルだけ:

1. 子に任せる作業から性能レベル (`L1`〜`L4`) を選ぶ (既定は `L2 (standard)`)。
2. `pjp child new` (立て直すなら `restart`) に `--level <レベル>` で渡す。model と effort は、使う CLI (既定は親と同じ CLI) の列から道具が引く。

### 1. 作業分類 (4 段階性能レベル)

| 性能レベル | 任せる作業 |
| --- | --- |
| `L1 (light)` | 直す中身 (どこを・どう) を依頼文で言い切れる定型作業: 文言・説明の直し、設定値の数行、形の決まった追加 (表に 1 行など、今ある形に倣うもの)、参照先の追従 (改名・移動に合わせる)。調べものも設計判断も要らず、失敗しても PR で気づいて戻せるものだけ |
| `L2 (standard)` (既定) | 直す所と方針がおおむね決まっている: ふつうの実装、原因の分かっている不具合の修正、今ある script にテストを足す・直す変更、今ある形に倣って中身を書く追加 |
| `L3 (deep)` | ミスが致命的: セキュリティ・認証・secret・権限に触れる、消す・外へ出すなど戻しにくい、public な repo に出す (push した commit と PR の文は、直しても跡が残る)、全部の会話・マシンに効く土台 (hook・guard・runner など) を直す。作業が小さくても 1 つでも当たれば `L3` 以上 |
| `L4 (top)` | 深い思考が要る: ゼロからの設計や調べものが要る、原因の分からない不具合、repo をまたいで合わせる、または `L3` で考えが足りず詰まったときの引き上げ先 |

### 2. CLI 別 `(model, effort)` 対応表

道具が引くのは `pjp` に入っている表で、下はその写し (**ここを直しても効かない**)。効いている表は `pjp agent level` で見る。この PC だけ替えるなら、
`~/.config/pjp/hub.toml` に、替える組だけを `[levels.L3]` の `claude = { model = "…", effort = "…" }` の形で書く (`pjp child rules` が、効いている表を
この本文の後ろに出す)。

| 性能レベル | `claude` (`--model` / `--effort`) | `agy` (`--model` / `--effort`) | `codex` (`--model` / `--effort`) |
| --- | --- | --- | --- |
| `L1 (light)` | `claude-opus-5-6` / `medium` | `gemini-4-neon-medium` / `medium` | `gpt-6.3-astra` / `low` |
| `L2 (standard)` (既定) | `claude-opus-5-6` / `high` | `gemini-4-neon-high` / `high` | `gpt-6.3-astra` / `medium` |
| `L3 (deep)` | `claude-opus-5-6` / `max` | `gemini-4-neon-xhigh` / `xhigh` | `gpt-6.3-astra` / `high` |
| `L4 (top)` | `claude-fable-5-2` / `max` | `gemini-4-carbon-high` / `high` | `gpt-6.3-astra` / `xhigh` |

### 選び方・調整・優先順位

- `L3 (deep)`・`L4 (top)` は特別な場面に取っておく値ではない。`L3` の項目に 1 つでも当たれば、作業が小さくても `L3` 以上にする (repo が public かは `gh repo view <owner/repo> --json visibility`)
- 迷ったとき: 「軽いか標準かで迷う」なら `L2 (standard)`、「致命的かもと迷う」なら `L3 (deep)`、「深い設計・原因究明が必要かもと迷う」なら `L4 (top)`
- `L1 (light)` に落とすのは、調べものも設計の判断も要らず、失敗しても PR で気づいて戻せる作業だけ。1 つでも外れたら `L2 (standard)` 以上
- 表は子ごとに、その子に任せる作業で引く。「repo をまたいで合わせる」は、子が自分で別の repo を読んで合わせるとき (指揮役が直す中身を決めて repo ごとの子に分けたなら、子ごとに引く)
- 段の境目は、子の報告の「effort の手応え」で動かす。「足りない」が出た作業は 1 回でも 1 段上げる (`L1` → `L2` → `L3` → `L4`)。「多すぎ」が続く作業は 1 段下げる。ただし「ミスが致命的」に当たる作業は、「多すぎ」が続いても `L3 (deep)` より下げない (考えの深さでなく、ミスの重さで `L3` 以上にしているため)
- ユーザーが CLI や生の `--model`・`--effort` を名指ししたときは、この表よりそちらを優先し、`--level` の代わりに丸めずにそのまま渡す (`--level` とは一緒に渡せない)
- `~/.config/pjp/hub.toml` の `[child]` / `[child.<cli>]` の `default_cli` と上限 `max_effort` は、このファイルの決まりより先に道具側で効く (上限を例外的に外すときだけ `--no-effort-cap`)。`model`・`default_effort` は、`--level` を渡さない子の既定
- 段の選び方や表を直す案は、会話の最後の報告に添えてユーザーに出す。承認を得てから、この PC だけなら選び方はこのファイル・model と effort は `hub.toml` の `[levels]` を、どの PC でもなら dotfiles の正本を直す

## CLI

- 既定は、**親 (ハブ) の端末と同じ CLI** (`--cli` を省く)。model と effort は、`--level` からその CLI の列で引かれる
- **effort の名前や上限の違いを理由に、ハブが勝手に別の CLI へ切り替えない** (例: `agy` ハブで `L3` や `L4` を選ぶときに `--cli claude` へ替えない)
- CLI を替えるのは、① ユーザーが CLI を名指ししたとき、② usage limit 等でこの節や `hub.toml` に明記された一時ルールがあるときだけ。usage limit で替える間はこの節に決まりを書き足し、戻ったら消す

<!-- 書き足す例 (usage limit が少ないときだけ書き足し、戻ったら消す):
- <月/日 時刻> に <CLI> の usage limit が戻るまで、L1 (light)・L2 (standard) の作業は `--cli <別の CLI>` にする (`--level` は替えない)
-->

## アカウント (`claude` の子)

- 既定は、ハブと同じアカウント (`--account` を省く)

<!-- 書き足す例:
- <月/日> まで `--account work` で立てる (既定のアカウントの usage limit が少ない)
-->

## マシン

- 既定は自動 (`--on` を省く。空きの多い SSH 先、無ければ手元の WSL)。`--on local`・`--on wsl` でしか動かない作業は skill `pjp-hc-child` の
  「子を立てる」

<!-- 書き足す例:
- <machine> は <月/日> まで使わない (道具に外させるなら hub.toml の [auto] の exclude)
-->
