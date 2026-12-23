# 閉包スキャンの findings (dotfiles の `nix/`)

flake.lock を上げる `update` (`nix/scripts/flake-lock-age.sh update "$PWD/nix"`) の最後に、閉包スキャン (`nix/scripts/closure-scan.sh`) が
ゲートとして挟まり、whitelist (`nix/vulnxscan-whitelist.csv`) に無い findings があると終了コード 1 で落ちる。数分〜十数分かかるので、裏で
流して出力を追う。

## ゲートが落ちたときの状態

- worktree の `nix/flake.lock` はすでに書き換わっている。PR を出すと、CI の閉包スキャンも同じ findings で落ちる
- 素で打ち直しても、その間に新しい公開が猶予を越えていなければ、同じ revision を選び直して同じ所で止まる。findings を片付けるまで前へ進まない
- `--no-scan` で飛ばすことは選択肢に入れない (発覚済みの侵害バージョンを猶予のあいだ固定し続けるのを防ぐ照合なので、飛ばすと遅延だけが残る)

## スキャナ (sbomnix) を組めずに止まったとき

「sbomnix を組めませんでした。試した pin:」で止まったら、findings ではなくスキャナの用意で落ちている (新しい pin でも、git の履歴の前の
pin でも組めなかった)。ゲートの判定に届いていないので、下の 2 択の話ではない。

- 並んだ pin とわけ (最初に組めなかった derivation か、`flake.lock を読めない: …` の nix のエラー) を出す。前の pin がどれも
  「読めない」なら、pin ではなく script か nix の側の問題なので、そのわけを添えて報告する
- 組める版の sbomnix を PATH に置けば、それで照らす (PATH にあれば組まない)。遅延を守った pin (前に入れた `flake.lock` の nixpkgs の
  rev) から取り、どの rev から取ったかを報告に書く。lock はもう書けているので、スキャンだけを流し直す:

  ```sh
  nix shell 'github:NixOS/nixpkgs/<前に入れた rev>#sbomnix' --command ./nix/scripts/closure-scan.sh scan
  ```

退いて照らせたとき (「sbomnix を対象の pin で組めなかったので、…で照らします」の警告が出て、ゲートまで届いたとき) は、ふだん
どおり findings を読む。

## findings を読む

出力の「成果物:」の行のディレクトリ (毎回変わる) を見る: `new-findings.txt` (whitelist に無い findings。`vuln_id<TAB>package`)・`vulns.csv`
(全件。whitelist の列つき)・`report.txt` (findings の表)・`scanner.txt` (照らした sbomnix と、取った pin)・`sbom.csv`。

後から読み返すなら、場所を固定して単体で流す (`report` は表示だけでゲートしない)。

```sh
./nix/scripts/closure-scan.sh report --out-dir <scratchpad>/closure-scan-out
```

## 切り分け

`new-findings.txt` の各行を A か B へ寄せる。

### A. CPE の誤マッチ (実在しない)

vulnix・Grype はパッケージ名から CPE を引くので、同名の別製品の CVE を拾う (`CVE-2007-1397` / `fish` は IRC の暗号化プラグイン FiSH、
`CVE-2021-21684` / `git` は Jenkins の Git Plugin のもの)。advisory の本文の影響製品・CPE を読み、閉包に入っているパッケージと一致するかを
見る。「名前が同じ」を一致の根拠にしない。

### B. 実在する CVE

さらに次を調べる。

- **pin を動かして直るか**: `flake-lock-age.sh resolve` が選ぶ先で修正版に届くか。pin と先端の版の差分は `closure-head-diff.sh`
- **修正が猶予より新しい側にしか無いか**: あるなら「期間付きの例外を足すか (`nix/release-age.nix`。全体・一部 nixpkgs・一部
  upstream。`nix/README.md` の「猶予の日数と例外」)・遅延を外すか」の話になる
- **到達性**: ワークステーションで実際に踏む経路があるか。閉包のどこに居るかは `sbom.csv`

## 2 択と、ユーザーに聞く線

対応は 2 つしかない。

1. **pin を動かす**: `flake-lock-age.sh resolve`・`update`。修正が猶予より新しい側にしか無いなら、`nix/release-age.nix` に期間付きの
   例外を足すか、`--min-age-days N` を下げる判断まで含む。例外は全体 (nixpkgs 全体を日付まで)・一部 nixpkgs (その package だけを
   日付までの nixpkgs から)・一部 upstream (nixpkgs に修正版がまだ無い package を upstream の配布物から)。一部の例外は、ほかの
   package から使われないアプリだけ (ライブラリは全体)
2. **意図して受け入れる**: `closure-scan.sh baseline` で whitelist へ追記し、comment に理由を書いて commit

> ⚠️ **どちらも、実行する前にユーザーへ持っていく。**
> whitelist は「安全と確かめた」印ではなく増分検知の基準線で、追記はリスク受容の意思表示。`--min-age-days` を下げるのは遅延を意図して
> 外す判断で、例外を足すのはそれを日付と範囲で区切って外す判断。どれも人が決めること。

### Claude がすること

切り分けと提案まで。

- `new-findings.txt` の全件を A と B に分ける。A は「どの製品の CVE か」まで書く
- B は、pin を動かして直るか・猶予を外さないと直らないかを調べる
- 表にして出し、そこで止まる (会話ならユーザーに聞く。定期実行なら PR の本文とチケットに書いて終わる)

出す形 (例):

| findings | 判定 | 根拠 | 推奨 |
| --- | --- | --- | --- |
| `CVE-20xx-xxxx` / `foo` | 誤マッチ | 別製品 Foo Server の CVE。閉包の foo は CLI | 受け入れ |
| `CVE-20xx-yyyy` / `curl` | 実在 / High | 修正は 8.x.y。猶予 7 日では届かない | 判断を要求 |

### 承認を得るまでしないこと

- `closure-scan.sh baseline` (whitelist への追記)
- `--min-age-days` を下げた `update`
- `nix/release-age.nix` への例外の追加
- `--no-scan`
- `flake.lock` を手で戻す・`git checkout` で捨てる (更新を無かったことにするのも判断)

承認が出たら実行する。`baseline` が書く comment は定型 (「baseline (YYYY-MM-DD): … 理由は棚卸しで追記」) なので、**承認で出た理由に
書き換えてから** commit する (定型のままだと基準線が読めなくなる)。

## 片付けたら

- 同じ `update` を打ち直すか、`./nix/scripts/closure-scan.sh scan` で緑を確かめてから、`flake.lock` (と whitelist・
  `nix/release-age.nix`) を PR に入れる
- whitelist への受け入れ・例外の追加・猶予を外した上げは、人の判断を受けて足す commit。依存の更新の skill の決まり (会話で受けた
  判断を足す commit・PR の分け方) に従う
- この PC への反映は merge の後にユーザーが打つ (SKILL.md の「反映」)
