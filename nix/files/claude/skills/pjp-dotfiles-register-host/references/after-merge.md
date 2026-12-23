# merge のあと、ローカル flake を仕上げる (手順 6。その PC)

登録の PR が merge されたとき・setup が「この PC のホスト … があります」と知らせたとき・登録したのにローカル flake に `tmp` や `initial` が
残っているときに読む (登録済みの PC の値を直した PR なら、下の 1 と 7 だけ)。`~/dotfiles/flake.nix` が clone の `nix/` を読むまで、setup は
登録したホストを選ばない。`<p>` などの前提は `SKILL.md`。

ローカル flake を移す手順は `pjp-dotfiles-apply-all` の `references/local-flake-migrate.md` が持つ (以下「移す手順」。skill は明示呼び出し専用なので、
ファイルを読む)。

1. clone を新しくする: `~/dotfiles/setup --steps private-fetch` (取得して fast-forward するだけで、switch しない。確認なしで流してよい)
2. merge のあとの本体と clone で比べ直す: `bash <p> compare --base <元のホスト> --private <clone>` が 0 (型を元にして値を足したなら、足した
   分だけ 1)。元のホストは、登録したファイルの頭のコメント (「元にしたホスト: …」) にある (今の本体に無いホストなら `references/removed-base.md` の写しで比べる)
3. ローカル flake が clone の `nix/` を読む形にする。道は 2 つ:
   - **値を書き足していない雛形** (新しい PC で 1 回目に置いたまま。`tmp` もほかの行も足していない。`--initial` が書いた `initial` だけを足した
     雛形も): `<本体>/nix/scripts/setup-local-flake.sh --force` で作り直す (`initial` も外れる)。退避は取らないので、`diff` で値が無いこと
     (`initial` なら、その塊だけが違うこと。WSL の PC の tmp の例 (コメント) の `windowsUserName` の名前は値ではない) を見せて確認を取ってから。
     作り直したら 7 へ
   - **値を書き足したあと** (`tmp` を足した・前の雛形の `local` に値がある): `--force` で作り直さず (値と足したホストが消える)、移す手順
     (prepare → 衝突 → compare) で移す。この時点の compare で、登録簿のホストが全部「同じ」で、この PC のホストが「dotfiles-private のホスト
     (…この PC のホスト)」と出ることを見る (前の雛形の `local` の値が型のホストから外れる分は「違う」と出る。移す手順の隣の `local-flake-migrate-old.md` の「段階 3 の雛形へ移すとき」)。
     prepare が「移すものはありません」と出したら (既に clone の `nix/` を読んでいる)、`prepare --always` で作業場所を作る。その compare では、
     この PC のホストは両側にあるので「同じ」と出る
4. `<作業場所>/new/flake.nix` で、登録したファイルへ移した値をローカル flake から外す (残すと 2 か所に同じ値が並び、片方だけ直してずれる)。
   - 足していた `tmp` を消す (**残すと `tmp` が登録したホストより先に選ばれる**。`initial` も同じ)
   - 前の雛形なら `local` を雛形の既定に戻す (例: `devTracker.enable = false`・`notion.profile = null`・port の行はコメントに戻す)
   - **既定と同じ値を明示した行 (`gitViaGh.enable = true` など) も外す** (登録したファイルに残っている。移す手順の「既定と同じ値をあえて書いた
     行は消さない」は、移すだけのときの決まり)
   - 手で足したホストも module も無ければ、外したあとの `new/flake.nix` は `<作業場所>/template.nix` と同じになる (`diff` で確かめられる)
5. もう一度 compare: 1 になり、違いは外した値の分 (登録簿のホスト) と、この PC のホストが足されることだけ、を確かめる。apply の前に
   `DOTFILES_LOCAL_DIR=<作業場所>/new bash <本体>/nix/scripts/setup.sh --which-host` が `<名前><TAB>private` を出すことも見る
6. 下の「確認の形 (merge のあと)」で出して承認を取り、`apply --accept-changes`
7. `~/dotfiles/setup --which-host` が `<名前><TAB>private` を出すことを確かめ、`~/dotfiles/setup --update` を流してよいかを聞く
   (`--host` は付けない。この PC で switch する)

## 確認の形 (merge のあと)

移す手順の「確認の形」に、次を足す。

- `--host` なしで当たるホストの中身は変わらない (上の 2 の compare が 0)。「同じ (shared/ の値だけ違う)」だったなら、shared/ が足す値の
  分だけ変わる (その値を並べる)。apply が「値が変わるので反映は setup --update」と出すのは登録簿のホストの話で、`setup --update` は lock を
  張り直し、登録したホストへ切り替えるために流す
- ローカル flake から外した値と、外したあとに効く場面 (前の雛形の `local` は `--host <型>` で当てたときだけ。`tmp` は消すので効かない)。
  `setup-local-flake.sh --force` で作り直すなら、作り直す前と後の差分 (stub → clone の 1 行と、雛形の版の印。WSL の PC なら tmp の例 (コメント) の
  `windowsUserName` の行も変わりうる。作り直すと、setup-local-flake.sh が引いた名前が入る)
- `DOTFILES_LOCAL_DIR=<作業場所>/new` の `--which-host` が `<名前><TAB>private` だったこと
