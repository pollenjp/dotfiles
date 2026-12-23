# ハブを作る・新しくする・子を立てるマシンを足す

## 作る・直す

Windows のハブは dotfiles の Windows の runner (手順 hc-hub) が作り・直す (ユーザーに runner を打ってもらい、ハブの会話からは打たない)。
Orca のハブ `~/o` は同じ道具の `--flavor orca` (`pjp-orca-hub` の 6.)。Linux のハブは、ハブにするマシンで打つ (setup は作らない)。

```text
pjp hub check                                       書かずに雛形との差を見る (差があれば終了コード 1)
pjp hub init                                        ~/h を作る・雛形との差だけを直す (打ち直してよい)
pjp hub init --dir '<一時ディレクトリ>'               雛形を試す
```

- 旧 herdr のハブとして作った WSL の `~/h` は、`git -C ~/h config pjp.hub.skill pjp-hc-hub` を付けてから `pjp hub init --dir ~/h` で hc 版にする
- 決まりのファイルは雛形 (dotfiles の `nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/`) が正で、手で直しても `init` が戻す。雛形を直した PR は、
  merge の後にユーザーが runner を打つと `~/h` に写る。作り済みの worktree の決まりのファイルは古いまま残り (`pjp hub hello` が !! で出す)、
  雛形に足した hook はその後に切った worktree から効く。hook の道具は PATH の `pjp` なので、新しくすれば作り済みの worktree でも効く
- 雛形を直す PR の前に試すなら、dotfiles の worktree の `nix/pkgs/pjp-tools` で `cargo run --bin pjp-hub -- init --dir '<一時ディレクトリ>'`
- 公開の雛形の `settings.json` は hook の登録だけを持つ。足し分の skill `pjp-hc-hub-private` に雛形の重ね (`assets/hub/settings.overlay.json` の
  `skillOverrides`) があれば重なる (壊れていれば、何も書かずにパスとわけを出して終了コード 2)
- ハブで `/skills` を開いて Esc で閉じると、その場の値が `.claude/settings.local.json` に残り、雛形の on より強くなる。pack の skill の説明が
  ハブで消えたら、まずそこを見る

## 子を立てるマシンを足す (hc の machine)

machine を足す・外すときは、ssh の設定やホストの宣言など、ほかに直すものもあるので、skill `pjp-machine-add-remove` (一覧にあれば) の順でなぞる。
hc の machine はハブごとに別に持つ。

子は `hc machine ls` の machine に立つ。SSH 先は `hc machine add <ssh の Host> [--name <名前>]` で足し、`hc machine rm <名前>` で外す (向こうの
端末は残る。先にその machine の子を片付ける)。Windows のハブの手元の WSL は次の形で足す (ディストリビューションの名前は `wsl.exe -l -v`)。hc の
設定を変えるので、ユーザーに伝え、よいと言われてから打つ:

```text
hc machine add --via 'wsl.exe -d <ディストリビューション> --cd ~ -e bash -lc' --name <名前>
```

- 名前は自由 (`pjp child new --on wsl` は名前によらず手元の WSL を選ぶ)。`hc exec --on`・`hc file write --on` には足した名前を渡す
- 名前を `local`・`auto` にした machine と、`wsl` にした SSH 先は `--on` で名指しできない (`pjp hub hello` が !! で出す)。
  `hc machine rename <名前> <新しい名前>` で替える (その machine の端末の住所も替わる)

## hook の作り

- 登録するのは雛形の `.claude/settings.json` (Claude Code)・`.agents/hooks.json` (Antigravity)・`.codex/hooks.json` (Codex)。書き込みの前に
  `pjp hub guard`、ユーザーの発言が届いたときに `pjp mark hook prompt` (答えを待つ印 `❓` を外す)、ターンの終わりに `pjp mark hook stop`。
  後の 2 つは、panel を開いていない・木の漏れ・panel.json の欄も見て文脈で知らせ、どう落ちてもターンを止めない (失敗は stderr だけ)
- `pjp` が PATH に無い・隣に `pjp-hub` が無いと、hook のエラーが出るだけで書き込みは止まらない (守りが効いていない)。dotfiles の道具を
  置き直してもらう (Windows は `dotfiles apply` の手順 pjp-tools、Linux は home-manager の switch)
- `Stop hook feedback` と出るのは、hook がターンを続けさせた印 (エラーではない)
