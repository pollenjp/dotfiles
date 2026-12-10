# Changelog

このリポジトリは [Semantic Versioning 2.0.0](https://semver.org/) に従って版番号 (`VERSION` と `nix/lib/version.nix`) を管理します。

- **MAJOR** (`X.0.0`): 旧互換エイリアス・旧状態ファイルフォールバックの撤去、ホスト定義スキーマの破壊的変更など、後方互換性のない変更
- **MINOR** (`x.Y.0`): 後方互換性を保った新機能・新しい道具やエージェント・新しい設定キー・配布バイナリの追加
- **PATCH** (`x.y.Z`): バグ修正・ドキュメント更新・CI 改善・依存パッケージ更新

版を切る時機と手順:

- 利用者の手元で反映 (Linux・WSL・macOS の `~/dotfiles/setup --self-update --update`・Windows の `dotfiles --self-update apply`) が要る変更 (新機能・修正) が main に入ったら、`## Unreleased` に溜めずに、その日のうちか作業の区切りで版を切ります。反映の要らない変更 (文書・CI など) は、次の版まで `## Unreleased` に溜めてかまいません。
- 版上げの PR は `VERSION`・`nix/lib/version.nix`・`CHANGELOG.md` だけを変えます (`## Unreleased` を `## <版> — <YYYY-MM-DD>` へ上げ、頭に空の `## Unreleased` を残す)。merge の後に、merge の commit へタグ `v<版>` を付けて push すると、`.github/workflows/release.yml` が公式 Release を作ります。

## Unreleased

- **herdr-app の worktree を消す小窓 (`pjp-worktree-remove`) が、hc の core の握る空のフォルダで分かりにくく落ちていたのを直し、core が worktree を今のフォルダにして起きるのを防ぐ手を足しました。** hc の core (`herdr-core serve`) は起こした hc の今のフォルダを受け継ぎ (upstream の Windows の `spawn_detached` は `CreateProcessW` に今のフォルダを渡しません。`hc update`・`herdr-core.exe update --from` も、打った hc が新しい core を起こします)、core が起こす hold と machine のつなぎ (`wsl`・`wslhost`・`ssh`) もそのフォルダを握り続けるので、Windows ではその worktree を消すと空のフォルダが残り、小窓は 4 回待った後に PID を並べた ✗ で終わっていました。小窓は、フォルダを消せなかった初めの失敗で握り手を調べ (親の PID と、herdr-core・hc のコマンドラインも読みます)、hc の core の一族が握っていれば待たずに打ち切って、✗ でなく「空のフォルダが残った」の警告にしてわけを出し、フォルダを herdr-app の home の `pjp-worktree-remove.leftovers.json` に控えます。控えたフォルダは、次に小窓を開いたときに裏で見て、控えの repo の worktree の登録に無く、リンクでなく、中身が空なら消します。防ぐ手として、pjp の道具 (`pjp child`・`pjp mark`・`pjp hub`) は hc と herdr-app の CLI をいつもホームで起こし (`pjp-core` の `herdr::command`)、`Install-HerdrApp.ps1` は `herdr-core.exe update --from` を `%USERPROFILE%` で打ち、`pjp hub hello` (Windows のハブ) は core の今のフォルダが worktree の中なら「hc の core」の行に !! を出します。`hc server restart` では、そのとき動いている hold が残るので、握られたフォルダは消えません (`win/README.md` の「hc の core の今のフォルダ」・dotfiles-private の ADR 156)。反映は、Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods`、pjp の道具は手順 `pjp-tools`)、Linux で `~/dotfiles/setup --update` です。

- **Windows の runner に、LINE のデスクトップ版を入っていなければ入れる手順 `line` を足しました。** LINE は winget の source (winget-pkgs) に無く、Microsoft Store の source (`msstore`) にだけある (`XPFCC4CD725961`) ので、`Install-WingetApp.ps1` に `-Source` (既定は `winget`。`msstore` も受けます) を足し、`winget list`・`winget install` の `--source` に渡すようにしました。msstore の source の同意 (Terms of Transaction) とパッケージの同意 (Microsoft Store のライセンス条項と LINE の利用規約) は、今までどおり渡している `--accept-source-agreements`・`--accept-package-agreements` で済ませます。runner の `winget_app!` の表には省ける `source:` の欄を足しました (ほかのアプリは今までどおり winget の source です)。道具の switch は `windowsLine` で、ほかの版を固定しない winget のアプリと同じく all で on、minimum では off です。LINE はこのユーザー (`%LOCALAPPDATA%\LINE`) に入り (UAC の確認は出ません)、入れ終えても起動しません (サインインは LINE を開いて手でします)。入れた後は LINE が自分で上がります。winget 以外で入れた LINE は `winget list --source msstore` で見つからないことがあり、そのときは 1 度だけ msstore から入れ直します。反映は Windows で `dotfiles --self-update apply` (LINE だけなら `dotfiles --self-update` の後に `dotfiles apply --steps line`) です (`win/README.md` の「LINE (Microsoft Store の source)」)。

## 1.3.0 — 2026-12-10

- **1Password を使わないホストでは、skill `pjp-secrets` の「値をファイルに平文で書かない」を努力義務にしました。** ホストの設定 (Linux・WSL・macOS は `dotfiles.onePassword.enable`、Windows はホストの値の `[tools] onePassword`) を、dotfiles が `~/.local/state/dotfiles/one-password.json` (Windows は `%USERPROFILE%` からの同じ相対パス) に `{"enable":<bool>}` で書きます (Linux は home-manager が全ホストに、Windows は runner の新しい手順 `one-password` (order 50・いつも) が)。skill はこれを読み、`false` のホストでは、平文を避ける手 (op・CI のシークレット・ユーザーの端末での `read -s`・道具のログイン) が無いときだけ、値をユーザーが自分の端末で書き、権限 600 (Windows は本人だけが読める ACL)・git に載らない・置き場所をチケットに残す、という条件で local のファイルに置くことを許します。控えが無い・読めないホストは今までどおり必須です。会話に貼らせない・端末に出さないはどのホストでも必須で、commit・チケット・cc-page・ログ・crontab の行・unit の `Environment=` にはどのホストでも書きません。共通の指示 (`nix/files/agents/INSTRUCTIONS.md` の「シークレット」) も同じ方針にしました。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です (skill `pjp-secrets` の「1Password の無いホスト」)。

- **Codex CLI の composer の Enter を「すぐ送る」(submit) に戻しました。** 1.1.0 で入れた部分管理は `[tui.keymap.composer]` を `queue = "enter"`・`submit = "ctrl-enter"` にしていましたが、hc send (herdr の space 間のやり取り・`pjp child send`・`pjp child report`・panel の送信) は文を貼り付けて Enter で送るので、作業中の Codex には列に積まれるだけでターンが終わるまで届きませんでした (Windows の herdr-app の上の `codex.exe` には Ctrl+Enter も届きません)。管理する値を `queue = "tab"` (Codex の既定の queue のキー)・`submit = ["enter", "ctrl-enter"]` にし、前の値の `config.toml` もこの 2 キーだけ書き換えます (他のキーとコメントは残します)。agy の `prompt.submit_alternate` は変えていません。反映は、Linux で `~/dotfiles/setup --update` (`bootstrap-codex-config.sh`)、Windows で `dotfiles --self-update apply` (手順 `codex-config`) です。動いている Codex には効かないので、起こし直してください。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) が、図の marks の `period` を秒のつもりで書いた値 (`1.6` など) で、panel 全体を描き直せなくなっていたのを直しました。** herdr-app の `loop()` (点滅する枠 pulse・行き来する点 dot) と `spin()` (流れる点 flow の輪) は、数でない・有限でない・100 ms より短い・24 時間 (86400000 ms) より長い period で投げ、描き直し全体が「This view could not be re-rendered」で止まって前に描けた版のままになります。mod の `mark()` は pulse・dot の period を 100〜86400000 に収め (`1.6` は 100 ms の速い点滅になります)、無い・数でない・0 以下なら既定 (pulse 1600・dot 2200) にします。flow の speed も、0・負・数でなければ既定の 40 px/s にし、輪が 1 回りする ms を同じ範囲に収めます。同じく herdr-app が投げる、`#` の後が 3・6・8 桁の 16 進でない color (打ち間違えた `#e5c07` など) は既定の色にし (`#rgba` は `#rrggbbaa` に広げます)、オブジェクトの label の text は空の字にし、オブジェクトでない mark・配列でない marks・字でない src でも投げないようにしました。`pjp hub bake` も period を同じ範囲に収めて焼き、`!!` の行で知らせます。skill `pjp-hc-hub` の `references/panel-figures.md` の「動きの置き方」に period の単位 (ミリ秒)・既定・範囲を書き、「確かめる」の script が period・speed・color の形も見るようにし、雛形 `assets/panel/sections.json` と `references/panel.md` の例の pulse に `"period": 1600` を書き、`panel.md` の古い mod の見分けの 1 行に `marks の period` を足しました。mod の試験 `win/herdr-app/pjp-hub-panel.test.mjs` に、herdr-app と同じく投げる偽の `loop()`・`spin()`・`child()` で marks の読み方を確かめる試験を足しました。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods`、`pjp hub bake` は手順 `pjp-tools`、skill は skill の手順が置き直します)、Linux で `~/dotfiles/setup --update` です (`main.js` の頭のコメントの「marks の period」)。

- **Linux・WSL・macOS の `~/dotfiles/setup --self-update` が、本体に続けて skill などの clone (dotfiles-private・agent-skills-private (旧 claude-skills)・agent-skills) も取る・進めるようにしました。** Windows の `dotfiles --self-update` と揃えます。dotfiles-private と agent-skills-private は clone があるときだけ fetch して fast-forward し (gitViaGh のマシンは gh の資格情報で先に試します。無ければこのホストでは使わないとして何もしません)、公開の agent-skills は無ければ資格情報なしの HTTPS で clone します。privateSkills が off のホストは agent-skills-private を、claude・agy・codex がどれも off のホストは agent-skills を見ません。取り方は配る手順の取得の部分そのもので、`bootstrap-agent-skills.sh`・`bootstrap-claude-skills.sh` に足した `--fetch-only` (取る・進めるだけで配らない) と、`bootstrap-dotfiles-private.sh` を呼びます。未 commit の変更・upstream 無し・fast-forward できない clone は触らずに警告し、オフラインでも止めず、警告は最後のまとめに `[clone の更新]` で載ります。本体を更新できたときは exec し直した新しい `setup.sh` が流すので、この版より前の本体からでも 1 回目の `--self-update` から効きます。配るのは今までどおり `--update` で、clone だけ進めると配った `SKILL.md` は古いまま `scripts/`・`assets/` は進めた clone を指すため、配る手順を流さない実行では残りの手作業で `--update` を知らせます。ふだんは `~/dotfiles/setup --self-update --update` で両方を流してください (`nix/README.md` の「clone も進める」)。

- **固定した `herdr-core` を 0.1.22 から 0.1.23 に上げ、0.1.23 の暗黙の起動でも gitViaGh の組が hc の子に届くようにしました。** 0.1.23 は、止まった core を暗黙に起こすとき (`hc ls`・`hc run`・`herdr-core connect` など) に呼んだ process の env を捨てて login の環境だけで立つので、包み (`nix/pkgs/herdr-core`) が足していた `GIT_CONFIG_*` (GitHub を gh の資格情報で通す組) が落ちます。gitViaGh のホストでは `~/.profile` と config.fish の login の初期化に、hc が login の環境を取り込むとき (`HC_LOGIN_CAPTURE` がある) だけ同じ組を足す行を置き、package の検査が本物の binary にその名前があるかを確かめます。`herdr-app` は 0.1.18 のままです。

- **この repo で PR を出す前に、diff で変えた名前の参照元 (呼ぶ側) と文字で結ばれた所 (言語をまたぐ label・雛形と配った写し・README と skill に同じことを書いた所・版の固定) を置き去りにしていないかを確かめる仕組みを入れました。** repo の skill `.claude/skills/pjp-dotfiles-ref-review` が rg と LSP で洗って同じ diff で直したかを確かめ、確かめ終えた HEAD に印を付けます。印の無い HEAD で `gh pr create`・`gh pr new`・`gh pr ready` を打つと止める hook を、Claude Code (`.claude/settings.json`)・Antigravity (`.agents/hooks.json`)・Codex CLI (`.codex/hooks.json`) の repo の設定に登録しました (確かめの要らない PR はコマンドの頭に `REF_REVIEW_SKIP='<わけ>'`)。文字で結ばれた所に付けた印 (`<name>.LINT.IfChange`・`<name>.LINT.ThenChange`) は新しい workflow `.github/workflows/ref-review.yml` が書き方と片方だけの変更を確かめ、`nix.yml` の lint は 4 つの `rust-toolchain.toml` の `channel` が同じかを比べます。T3 Code と ghq の版の写しも Windows の試験で突き合わせます。`AGENTS.md` に「変える前に参照元を洗う」「コメント」「review」の段を足しました。この repo で作業するときだけ効くもので、各 PC での反映は要りません。

### 移行手順 (Migration)

ホストの値を書き換えずに済みます。いつもの更新だけで揃います。

1. **更新の実行**:
   - Linux・WSL・macOS (bash): 本体を更新すると exec し直した新しい `setup.sh` が clone を進めるので、v1.2.0 以前の本体からでも 1 回目から skill などの clone (dotfiles-private・agent-skills-private・agent-skills) も進みます。配り直しも要るので `--update` を付けて流します。
     ```sh
     ~/dotfiles/setup --self-update --update
     ```
   - Windows (PowerShell): herdr-core の固定した版 (0.1.23)・ハブの panel の mod `pjp-hub-panel`・pjp-tools・Codex CLI の設定・skill `pjp-secrets` を入れ直します。
     ```powershell
     dotfiles --self-update apply
     ```
2. **hc の core の立て直し** (gitViaGh のホストで hc を使うマシンだけ): 立っている core は前の版と前の env のままなので、更新の後に login の環境で立て直します。立っている端末 (会話) は残り、新しい版と env は次に立てる端末から効きます。手順は `nix/README.md` の「hc の core の env と hc の子の PATH」です。
   - SSH 先の Linux: herdr-app の外の素の SSH のログインで `hc server restart --fresh`
   - WSL: Windows の PowerShell から `wsl.exe -d <ディストリビューション> --cd '~' -e bash -lc 'hc server restart --fresh'`
3. **Codex CLI の起こし直し** (Codex CLI を使うマシンだけ): composer の Enter を「すぐ送る」に戻した設定は、動いている Codex には効かないので、更新の後に起こし直します。

## 1.2.0 — 2026-12-10

- **Antigravity (agy) と Codex CLI にも superpowers の skill を配り、念押しの run-through (superpowers の skill を読んだ直後に「PR まで走り切る」を差し込む) を足しました。** superpowers (`obra/superpowers`) の版・tag の zip の SHA-256・配る skill を `nix/pkgs/superpowers/release.json` に固定し (今は v7.0.2。Claude Code の公式の plugin と同じ commit)、Linux では home-manager が `~/.gemini/config/skills`・`~/.codex/skills` に張り、Windows では runner の新しい手順 `agy-superpowers`・`codex-superpowers` (order 52) が zip を落として SHA-256 と skill の名前を照らしてから写します。skill の本文は書き換えません (upstream の skill は道具に中立で、`using-superpowers` の `references/antigravity-tools.md`・`codex-tools.md` が読み替えの表です)。Claude Code は今までどおり plugin で入れます。agy・Codex には Skill tool が無く skill の `SKILL.md` をファイルとして読むので、念押しのアダプタが「skill の置き場の `<名前>/SKILL.md` を読んだ」(agy は `read_file`・`view_file`、Codex はシェルのコマンド) を Skill に直し、`run-through-nudge.sh` (Windows は Rust の版) が `PJP_HOOK_AGENT` のときに素の名前を `superpowers:<名前>` と読んで、文の正本の場所をそのエージェントの `AGENTS.md` にします。人が `/<名前>` (agy)・`$<名前>` (Codex) で呼んだ skill は本文が直に入って道具の呼び出しが無いので、知らせません。反映は、Linux で `~/dotfiles/setup --update` (home-manager が skill と hook を置き、`bootstrap-agy-hooks.sh`・`bootstrap-codex-hooks.sh` が登録します)、Windows で `dotfiles --self-update apply` (手順 `agy-superpowers`・`codex-superpowers`・`agy-hooks`・`codex-hooks`) です。Codex は足した hook を `/hooks` で信頼すると動きます (`nix/README.md` の「superpowers を agy・Codex に配る」・`win/README.md` の「superpowers の skill (agy・Codex)」)。

- **Windows の runner に、Orca の匿名の使用状況データの送信 (テレメトリ) を切るユーザー環境変数を置く手順 `orca-settings` を足しました。** Orca の「匿名の使用状況データを共有する」の値は Orca の SQLite にあってファイルで書けないため、Orca が画面の値より先に見る環境変数 `ORCA_TELEMETRY_DISABLED=1` と `DO_NOT_TRACK=1` を、このユーザーの環境変数に置きます。`DO_NOT_TRACK` はほかの道具も読む汎用の変数なので、それを読むほかの道具の送信も止まりえます。道具の switch は Orca を入れる手順 `orca` と同じ `windowsOrca` (all で on・minimum では off) で、`orca` (order 97) の後 (order 98) に流れます。読み書きと、別の値が入っているときに上書きする扱いは `t3-code-settings` の `T3CODE_TELEMETRY_ENABLED` と同じで、runner の共通の `steps/user_env.rs` に移しました。動いている Orca には効かないので、書いたら Orca を終えて (タスクトレイからも) 起こし直してください (apply の行の ※ も知らせます)。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「Orca のテレメトリ」・dotfiles-private の `docs/adr/154_win_orca_telemetry_env_*`)。

- **Windows に配る Orca の keybindings.json から worktree の移動の割り当てを外し、Orca の既定の `Ctrl+Shift+↑↓` に戻しました。** `win/orca/keybindings.json` は worktree の移動 (`worktree.navigateUp`・`worktree.navigateDown`) を `Mod+Alt+ArrowUp`・`Mod+Alt+ArrowDown` (Windows では `Ctrl+Alt+↑↓`) にしていましたが、Windows の Orca 1.4.286 ではそのキーで worktree が移りませんでした (Windows は Ctrl+Alt を AltGr として読み、Orca の renderer は AltGr の付いた keydown を捨てるため、と見ています)。2 行を消し、Orca の既定 (`Mod+Shift+ArrowUp`・`Mod+Shift+ArrowDown`) に戻しました。tab の移動 (`Ctrl+↑↓`) と `Ctrl+W` を端末へ渡す割り当ては変わりません。反映は Windows で `dotfiles --self-update apply` です (手順 `files` が `%USERPROFILE%\.orca\keybindings.json` を配り直します。`win/README.md` の「Orca の keybindings.json」)。

- **Antigravity (agy) と Codex CLI にも、Claude Code の念押しの hook (nudge) を入れました。** 判定は今の hook (Linux は `nix/files/claude/hooks/` の bash の版、Windows は runner の Rust の版) をそのまま使い、エージェントごとの入出力の形を直すアダプタを挟みます。Linux では agy・Codex とも、pr-assignee (assignee なしで PR を作った)・video-offer (PR を作った・設計を書き出した)・lang (作り始め・依存を足すコマンド) の 3 つを、Windows では Windows の Claude Code と同じく pr-assignee を入れます。Codex は PreToolUse・PostToolUse の `additionalContext` で文脈に文を足せるので、Claude Code と同じ event に置きます (`nix/files/codex/hooks/codex-nudge-adapter.sh`・Windows は `codex-hook pr-assignee-nudge`。video-offer は `apply_patch` の `*** Add File:` を「新しく作った」と読みます)。agy の PostToolUse には文脈に文を差し込む口が無い (出力は道具の結果を差し替える `overwriteResult` だけ) ので、道具の結果は書き換えず、PostToolUse では念押しの文を会話ごとの控え (`<artifactDirectoryPath>/scratch/dotfiles-nudge.jsonl`) に書くだけにし、PreInvocation (次にモデルを呼ぶ前) で控えを取り出して消し、同じ文を 1 回にまとめて `injectSteps` の `systemMessage` で差し込みます (`nix/files/agy/hooks/agy-nudge-adapter.sh`・Windows は `agy-hook pr-assignee-nudge` と `agy-hook nudge-inject`)。agy の PreToolUse にも差し込む口が無いので、agy の lang はコマンドを打った後の知らせになります。skill の有る無しはそのエージェントの skill の置き場で見て、lang の文の Claude Code 固有の言い方 (`Skill tool`・`CLAUDE.md`・`.claude/rules`) は、アダプタが渡す `PJP_HOOK_AGENT` で外します。run-through (superpowers の skill を読んだ直後) は、superpowers がまだ agy・Codex に配られていないので入れていません (後の PR で配る予定)。反映は、Linux で `~/dotfiles/setup --update` (home-manager が hook を置き、`bootstrap-agy-hooks.sh`・`bootstrap-codex-hooks.sh` が登録します)、Windows で `dotfiles --self-update apply` (手順 `agy-hooks`・`codex-hooks`) です。Codex は足した hook を `/hooks` で信頼すると動きます (`nix/README.md` の「Antigravity (`agy`) の設定と導入」「Codex CLI の設定と導入」・`win/README.md` の「Claude Code の設定」の念押しの表)。

- **Windows の runner に、cc-pages (cc-page のページを見せるローカルの web ビューア。自作の OSS) を入れて常駐させる手順 `cc-pages` を足しました。** 道具の switch は `windowsCcPages` で、Linux の `dotfiles.ccPages.enable` と同じく all で on、minimum では off です。`win/cc-pages/release.json` に固定した版の Release の zip (`cc-pages-windows-<amd64|arm64>.zip`) を落とし、SHA-256 を固定した値と比べ、`cc-pages.exe --version` が固定した版を名乗るのを確かめてから `%LOCALAPPDATA%\dotfiles\bin\cc-pages.exe` に置き、ユーザーの PATH に足します。常駐はタスク スケジューラの task (今のユーザーのログオンと 1 分ごと。`cc-pages-serve-<SID>`) で、`conhost.exe --headless` から `cc-pages serve` を窓なしで起こし、`http://localhost:<port>` が答えるのを確かめます (exe・config.toml・task を替えたら serve を止めて起こし直します)。待ち受けの port はホストの値の `[ccPages] port` (Linux の `dotfiles.ccPages.port`。書かなければ 7777) で、書いたホストだけ `%USERPROFILE%\.config\cc-pages\config.toml` に `addr` を書きます。同じ port を status line の 📄top (statusLine の command の `--cc-pages-port`) と footer の cc-page の規則にも入れます (`windowsCcPages` によりません)。固定した版は cc-pages の v0.1.1 (amd64・arm64) です。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「cc-pages」)。

- **Windows の runner の手順 `rufus` が、Rufus のスタートメニューのショートカットも置くようにしました。** winget の portable は exe を置いて PATH に足すだけでショートカットを作らず、スタートメニューの検索は PATH を見ないので、入れた Rufus がスタートメニューに出ませんでした。`Install-WingetApp.ps1` に `-Shortcut <名前>` (`-Command` と組で渡す) を足し、このユーザーのスタートメニュー (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\<名前>.lnk`) に、winget の置き場所 (`%LOCALAPPDATA%\Microsoft\WinGet\Packages\<ID>_<source>\`) の exe を指すショートカットを置きます (アイコンは exe のもの。UAC は出ません)。置き場所の名前に版は入らないので `winget upgrade` でも指す先は変わりません。`WinGet\Links` の別名は、開発者モードでない Windows では作られないので指しません。ショートカットが無い・指す先が今の exe と違うときは、入っていても `-Check` が終了コード 1 と「→ … で揃える」を出し、apply が作り直します。手順 `rufus` は `-Shortcut Rufus` を渡します。反映は Windows で `dotfiles --self-update apply` です (Rufus が入っている PC なら、`dotfiles --self-update` の後に `dotfiles apply --steps rufus` でショートカットだけ足せます。`win/README.md` の「winget のアプリ」)。

- **Windows の runner に、Orca (`stablyai/orca` の desktop app。winget の `StablyAI.Orca`) を固定した版で入れる手順 `orca` を足しました。** 道具の switch は `windowsOrca` で、all で on、minimum では off です。版は `win/orca/Install-Orca.ps1` の `-Version` の既定値 (`1.4.286`。winget-pkgs に載って 7 日以上たった最新の版) で、Thorium Reader と同じく入っていないときだけ入れて `winget pin` を足し、入っていれば上げません。per-user の installer なので UAC の確認は出ません。入れた後は Orca が自分で上げるので、Orca の Settings → Updates の「Update delay」を 7 days にしてください。新しい版の知らせ (`pin-updates`・`winget-versions`・`check-winget-version.sh --dates orca`) にも載せました。反映は Windows で `dotfiles --self-update apply` (Orca だけなら `dotfiles --self-update` の後に `dotfiles apply --steps orca`) です (`win/README.md` の「Orca」)。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) のまとめのペインに「問い N 件」と「開く」のボタンを足しました。** panel.json に問いがあり、同じ tab に問いのペインが無いときだけ出し (自動では開かない)、押すとハブの端末を右に割って問いのペインを開きます。ハブが問いを書いたのに問いのペインを開き忘れた・割るのに失敗した・ユーザーが閉じたときに、ユーザーが自分で開けます。合わせて pjp-tools に `pjp hub panel questions --scratchpad '<会話の scratchpad>' [--open | --close]` を足しました。問いのペインを控え (`hub-panel-panes.json`) でなく hc の doc herdr-app から引き、控えを合わせ、`--open` は無ければ開き、`--close` は全部閉じます (ボタンで開いたペインも数えるので、問いのペインが 2 つにならず、答えの後に閉じられます)。skill `pjp-hc-hub` の `references/panel.md` の「問いを出す」「答えが届いたら」「開き直す」をこの道具の手に替えました。mod の試験 `win/herdr-app/pjp-hub-panel.test.mjs` を足し、CI の workflow `pjp-spaces` が流します。

- **Windows の runner に、Rufus (USB にイメージを書く道具。winget の `Rufus.Rufus`) を入っていなければ入れる手順 `rufus` を足しました。** 道具の switch は `windowsRufus` で、ほかの版を固定しない winget のアプリと同じく all で on、minimum では off です。Rufus は exe の portable で、このユーザーに入ります (入れるときに UAC の確認は出ず、Rufus を起こすたびに出ます。昇格した PowerShell では winget が入れないので、普通の PowerShell で流してください)。入っているかは `winget list` と PATH の `rufus` (`-Command rufus`) で見ます。反映は Windows で `dotfiles --self-update apply` (Rufus だけなら `dotfiles --self-update` の後に `dotfiles apply --steps rufus`) です (`win/README.md` の「winget のアプリ」)。

- **ハブの会話が panel (herdr-app の mod `pjp-hub-panel`) のまとめを、一発目に道具の 1 手で開くようにしました。** pjp-tools に `pjp hub panel open --scratchpad '<会話の scratchpad>'` を足しました。panel を使えるハブ (hc の端末の中・ハブの中・herdr-app の home に mod の `main.js`・PATH に herdr-app と pwsh 7.3 以降) で、初めの panel.json (title は space の名前、進み具合の木の根にその会話の行) を `<scratchpad>\hub-panel\panel.json` に書き (無いときだけ)、会話の端末のペインを割って role summary で開き、`pane.swap` で端末の左へ移し、split で動いたキーボードを戻し、控え `<scratchpad>\hub-panel-panes.json` と label `pjp.panel` を書くまでを 1 回で打ちます。もう開いているか (同じ panel.json か) は、herdr-app がこのマシンの tab のペインを書く hc の doc `herdr-app` で確かめ、開いていれば開きません (欠けた控えと label だけを埋めます)。見ていない tab で開いたときは、ユーザーが来たときにキーボードを端末へ戻す `pjp hub panel refocus` を出します。`pjp hub hello` に panel の行を足し、開いていなければ開くコマンドを出します。ハブの雛形の hook (`pjp mark hook prompt`・`stop`) は、panel を開いていない会話 (label `pjp.panel` が無い) に、最初の発言で開くコマンドを差し込み、ターンの終わりにその会話で 1 回だけ続けさせます (知らせたことは label `pjp.panel.nudged` に残し、2 回目は止めません)。T3 Code の会話・mod の無いハブ・pwsh 5.1 しか無いハブでは、どれも何もしません。skill pjp-hc-hub の「1. 会話の始め」と `references/panel.md` の「開く」を、道具で開く手に書き直しました (`/pjp-hc-hub-panel` と `/pjp-hc-hub-panel-qa` が panel を開く手も同じ道具にしました)。反映は、Windows で `dotfiles --self-update apply` (手順 pjp-tools が道具を、skill の手順が skill を置き直す。雛形の hook の登録は変えていないので、作り済みの worktree の会話でも効きます) です (dotfiles-private の `docs/superpowers/specs/2026-12-09-hub-panel-first-open-design.md`)。

- **Windows の runner に、Discord の「起動時に自動で開く」と「システムトレイに最小化」を off にする手順 `discord-settings` を足しました。** どちらも Discord の設定 (System → General) のトグルで、既定は on です。道具の switch は Discord を入れる手順 `discord` と同じ `windowsDiscord` (all で on・minimum では off) で、`discord` (order 97) の後 (order 98) に流れます。自動起動は settings.json ではなくこのユーザーのレジストリの値なので、`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` と `…\Explorer\StartupApproved\Run` の値 `Discord` を消します (Discord の画面でトグルを off にしたときと同じです。Discord が動いていても消します)。トレイへの最小化は `%APPDATA%\discord\settings.json` の `MINIMIZE_TO_TRAY` を `false` にします (ほかのキーと順は残し、Discord と同じ形で書きます。前の中身は `%LOCALAPPDATA%\dotfiles\state\discord-settings\backup\` へ写します)。Discord が動いている間に settings.json を書くと、Discord がその後に画面で変えた値を保存しなくなるため、動いていれば書かずに ⚠ で知らせます。そのときはタスクトレイの Discord を「Discord を終了」で終えてから、`dotfiles apply --steps discord-settings` を流し直してください。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「Discord の自動起動とトレイ」・dotfiles-private の `docs/superpowers/specs/2026-12-09-win-discord-settings-design.md`)。

- **herdr-app の会話の木 (mod `pjp-convo-tree`) で、hc の親の無い space が「その他」に落ちていたのを、会話の木に寄せるようにしました。** `herdr-app do space.new` で立てた端末には hc の `parent` が付かず (hc には後から付ける手も無く)、ハブの会話がほかのマシンに作った space が木に並びませんでした。hc の `parent` の無い端末に label `pjp.parent=<住所>` (hc の `parent` と同じ形。例 `t42`・`u24/t10`) があり、その端末が生きていれば hc の `parent` と同じに扱います (後から `hc label u24/t10 pjp.parent=t42` と打てば寄ります)。それでもどの木にも入らない space は、space の名前の頭のチケット ID (`TKT-1431 aws (u24)` の形) か、中の生きている端末の label `pjp.ticket` で、同じ ID の `pjp.ticket` を持つ会話 (`pjp.role=hub` の端末) がちょうど 1 つなら、その会話のペインの下に子の space として入れます (0 個・2 個以上なら今までどおり「その他」)。寄せた space の行は、中が空の端末だけでも出し、名前のホバーに寄せ方を出します。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「会話の木 (pjp-convo-tree)」)。

- **Claude Code on the web (claude.ai/code の cloud の VM) の対応をやめ、関わるものを外しました。** 外したのは、環境の setup script が流して VM の `~/.claude/` を組み立てる `nix/scripts/claude-cloud/` (`bootstrap-claude-cloud.sh`・`CLAUDE.cloud.md`・`skip-skills.txt`) と、その試験 (`nix/tests/bootstrap-claude-cloud.test.sh`・flake の check `bootstrap-claude-cloud-test`)、`nix/README.md` の節「Claude Code on the web (cloud) で使う」と「claude.ai/code の環境」です。cloud の bootstrap だけが渡していた `nix/scripts/bootstrap-claude-skill-overrides.sh` の `--no-host-option` も外しました (渡すと知らない引数で exit 2 になります。setup から流す形は変わりません)。hook の文言からも cloud の案内を外しました (`install-iac-guard` が IaC を止めたときの「`--no-iac-guard` で外せる」と、`docs-guard` が返す書き先の取り方の「cloud: session に足す」。Windows の runner の同じ hook も同じ)。手元の Linux・macOS・Windows の動きは変わりません。claude.ai/code に作った cloud の環境は repo からは消せないので、要らなければ claude.ai/code の環境の設定で消してください。

- **Windows の runner の手順 `op-reason` が、MSI で入れた後も導入方式を「zip」と読み、毎回の apply で MSI への移行をやり直して `msiexec` の終了コード 1603 で落ちていたのを直しました。** per-user の MSI の登録は `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall` に出るとは限らず、`Install-OpReason.ps1` はそこだけを読んでいたため登録を見落とし、同じ ProductCode の MSI を `/i` で入れ直そうとして (入れ直しは入れたときの MSI を探すが、それは消した一時ファイル) 落ち、前の中身に戻っていました (動きは変わらず、⚠ が出続けていました)。登録は Windows Installer の API で op-reason の MSI の UpgradeCode から引くようにしました (COM を使えないときだけ HKCU・HKLM の `Uninstall` と `Installer\UserData` を探します)。あわせて、登録のある MSI が新しい MSI の MajorUpgrade で上がれないとき (同じ版・新しい版・別の置き場所) は前の中身を退避して先に `msiexec /x` で外してから入れ、同じ版の Feature の変更 (`-PowerShellEntry` の付け外し) も `REMOVE=` の入れ直しをやめて同じ形にしました。落ちたときは入れかけた MSI の登録も外し (外せなければ、登録が残ったことと外すコマンドを出します)、登録だけが残って置き場所の中身と食い違う道を塞ぎました。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「op-reason」)。

- **Windows のホストの値の受け持ち (`[runner] enable`。runner と WSL の setup のどちらが Windows へ配るかの switch) をやめました。** WSL から配る仕組みは上の項で無くなったので、runner はいつも全部の手順を流します (今 `enable = true` のホストの動きは変わりません)。`[runner] enable` を書いたホストの値は止めずに読み、check と apply に「やめた設定」と警告を出します (行を消してください。`[runner] min_version` はそのまま書けます)。受け持ちが WSL のホスト向けの分かれ道と文 (apply で流さない手順・取り込みを止める・`dotfiles list` の「(Windows だけ)」など) を外し、`win/openssh/Install-Sshd.ps1` の `-KeysFrom` (鍵の写しを置くのが runner か WSL か) も外しました。雛形 `win/templates/host.minimum.toml` から `[runner] enable` を外し、ホストの要約から受け持ちの列と行を外しました (行が残るホストには「やめた設定」の行が出ます)。

- **環境によらない公開の skill 8 個を新しい public な repo `pollenjp/agent-skills` へ移し、dotfiles はその clone から配るようにしました。** 移したのは `pjp-d3js`・`pjp-drawio`・`pjp-plantuml`・`pjp-dep-release-age`・`pjp-gh-pr-create`・`pjp-gh-repo-create`・`pjp-nix-flake`・`pjp-repo-multi-agent` で、名前 (`pjp-<名前>`) と配り方 (3 エージェント別の render・`@SKILL_DIR@`・条件ブロック・`pjp-targets`・pack の skill を名前だけにする `skillOverrides`) は変わりません。agent-skills では Claude Code の plugin `pjp` (`/pjp:drawio` の形) としても配りますが、dotfiles のマシンでは plugin を入れないでください (同じ skill が 2 つ並びます)。`pjp-secrets` と、dotfiles の道具と一緒に直す skill (`pjp-hc-*`・`pjp-dotfiles-*`・`pjp-pack-hc`) は dotfiles に残ります。
  - **Linux**: setup の新しい手順 `bootstrap-agent-skills` (`nix/scripts/bootstrap-agent-skills.sh`。order 56。Claude Code・Antigravity・Codex CLI のどれかを入れるホストで流れ、`privateSkills.enable` によりません) が、agent-skills を `$(ghq root)/github.com/pollenjp/agent-skills` へ資格情報なしの HTTPS で clone (あれば fetch して fast-forward) し、`~/.claude/skills`・`~/.gemini/config/skills`・`~/.codex/skills` へ実体展開します。clone の場所は `~/.local/state/dotfiles/agent-skills-dir` に控えます。home-manager は 8 個を配らなくなり、switch が前のリンクを外します。取れないとき (オフライン・まだ clone が無い) は警告して続け、前に配ったものは消しません。
  - **Windows**: bootstrap (`win/bootstrap/Install-Bootstrap.ps1`。どの形でも) が agent-skills を資格情報なしの HTTPS で clone し、`dotfiles --self-update` が進め (clone が無ければ同じく clone します)、runner の新しい手順 `claude-agent-skills`・`agy-agent-skills`・`codex-agent-skills` (order 51。各エージェントの道具で on) が配ります。**前からの PC は、初めの 1 回を `dotfiles --self-update` (apply を付けない) にしてから `dotfiles --self-update apply` を打ってください。** 開いている `dotfiles` 関数が呼ぶ self-update の script は pull する前の古いもので agent-skills を知らないので、初めから `dotfiles --self-update apply` を打つと、その apply では 8 個が片付けられたまま置かれません (もう一度 `dotfiles --self-update apply` を打てば揃います)。
  - dotfiles・agent-skills-private と同じ名前の skill が agent-skills にあれば、agent-skills の方は配らずに知らせます (移した後に古い写しが残る事故を、黙って片方にしないため)。移した skill の試験 (`pjp-drawio-export-test`) と skill の `flake.lock` の検査 (`lock-age`) は agent-skills の CI へ移しました。
  - 反映は Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update` の後に `dotfiles --self-update apply` です (`nix/README.md` と `win/README.md` の「公開の skill 置き場 (agent-skills)」・dotfiles-private の `docs/superpowers/specs/2026-12-08-agent-skills-plugin-design.md`)。

- **Windows の PowerShell で `ssh`・`scp`・`sftp` の後に Tab を押すと、ssh の設定の `Host` の名前が候補に出るようにしました。** PowerShell 本体にも Windows の OpenSSH にも Host の補完は無く、ファイルの名前の補完に落ちていました。`dotfiles.ps1` が `Register-ArgumentCompleter -Native` で登録し (PowerShell 7・Windows PowerShell 5.1。`ssh.exe` と打っても効く)、`%USERPROFILE%\.ssh\config` から `Include` (`config.d\*.ssh_config`) を辿って `Host` の行の名前を集め、打ちかけの語で前方一致で絞ります (`user@` は残す)。設定は Tab を押したときに読むので、PowerShell の起動は遅くなりません。`scp` では `host:` の形で出して手元のファイルの補完も並べ、どのコマンドでも `-J` の値 (踏み台) にも出します。値を取るオプションの値 (`-p 22`・`-i <鍵>` など)・ssh の宛先より後ろ (遠くで動かすコマンド)・sftp の 2 つ目のオペランドには出さず、PowerShell のファイルの補完のままです。反映は Windows で `dotfiles --self-update apply` を流し (手順 `files` が `dotfiles.ps1` を配り直す)、開いている PowerShell で `. $PROFILE` を打つか、開き直します (`win/README.md` の「ssh の Host の補完」・dotfiles-private の `docs/superpowers/specs/2026-12-08-win-powershell-ssh-host-completion-design.md`)。

- **Windows の既定のアカウント (`personal`・`work`) も、ホストの値の宣言 `[claude.tokens.<名前>]` で `claude setup-token` の token のアカウントにできるようにしました。** 宣言して `dotfiles apply` した PC では `claude-<名前>` が `%USERPROFILE%\.config\claude-accounts\<名前>.env` の token (DPAPI の暗号文・`op://`) で起き、`claude-account` の `list` (種類が `token`)・`check`・`set-token`・`audit` もそのアカウントを token のアカウントとして扱います (`pjp token-push` もそのまま流せます)。Linux の宣言 `dotfiles.claude.tokens.<名前>` と同じ決まりで、launcher と `claude-account` は手順 `claude-tokens` が宣言から書く `%USERPROFILE%\.local\state\dotfiles\claude-tokens.json` を使うたびに読んで決めます (読めない形なら、既定のアカウントは起こさずに止まります)。token が無ければ `claude-<名前>` は置き方を出して止まります (`/login` に黙って落としません)。宣言の無い PC は今までどおり subscription (`/login`)、素の `claude` (`default`) は今までどおり宣言できません。棚卸しは、宣言の無い既定のアカウントの token のファイルを宣言漏れとして、`remove` でなくファイルを消す手を出します。Linux の `tokenDefaults` との突き合わせを runner の試験 (`win/runner/tests/claude_parity.rs`) に足しました。手順は `win/README.md` の「既定のアカウントを token で起こす (personal・work)」です。

- **WSL の setup が repo 直下の `win/` を Windows へ配る仕組み (`dotfiles.wsl.windowsFiles`) をやめ、関わるものを外しました。** Windows の受け持ちは Windows の runner (`win/runner/`。`dotfiles apply`) だけになりました。外したのは module `nix/home/modules/windows-files.nix` (`~/.local/state/dotfiles/windows-files.json`・`windows-sshd.json` と、WSL の PATH の `pjp-google-ime`)・`nix/lib/windows-files.nix`・setup の手順 `nix/scripts/bootstrap-windows-*.sh` (18 本) とその試験・CI の `bootstrap-windows-*.sh --check` の手順・runner の試験のうち WSL の script と突き合わせていたもの・ローカル flake の雛形 (tmp の例と `--initial` の塊) の `windowsFiles` の行です。Windows の道具の switch (`windowsClaudeCode`・`windowsHerdr` など 30 個) は Nix の option から、表 `nix/lib/groups.nix` の Windows の runner だけが読む道具へ移しました (runner の `[tools]` の名前と、`win/runner/groups.json` の既定は変わりません。`nix/groups.md` に「Windows の runner だけが読む道具」の表を足しました)。`dotfiles.wsl.windowsFiles` (下のどの名前も) は書いても評価を止めず、何もせずに「はやめました」と警告します (ホストのファイルから行を消してください)。`dotfiles.wsl.windowsUserName` は 1Password の op-ssh-sign のパスに使うので残ります。op-reason の SSH の中継 (`dotfiles.opReason.sshRelay.enable`) の既定は、`windowsFiles.enable` の条件を外し、all の WSL + 1Password のホストで on になります。依存の更新の skill が読む Windows の固定した版の口は `nix/scripts/windows-pin-updates.sh` (`--candidates`・`--list --json`。setup の手順ではなくなりました) に移しました。runner の受け持ち (`[runner] enable`) は下の項で外しました。ローカル flake の雛形を変えたので、雛形の版の印が変わり、`setup --update` が移す道具 (`local-flake-migrate.sh`) を知らせます。

- **Windows の道具の switch `windowsChrome` (Google Chrome を入っていなければ入れる手順 `chrome`) を設定グループ minimum から外し、既定を all だけ on にしました。** Chrome は winget の `Google.Chrome` (machine スコープの MSI) で入れるので入れるときに UAC の確認が出て、UAC の確認を通せない PC (会社の PC など) では入れられないためです。minimum のホストで Chrome を入れるなら、ホストの値 (dotfiles-private の `win/hosts/*.toml` か手元の `host.toml`) の `[tools]` に `windowsChrome = true` を書いてください (Nix の `dotfiles.wsl.windowsFiles.chrome.enable` の既定も all だけ on)。**minimum で `windowsAgy = true` にしているホストは、`windowsNodejs = true` に加えて `windowsChrome = true` も書く必要があります。** 書かないと、runner は `windowsChrome` を自動で on にせず、ホストの値を読むときに「`[tools] windowsChrome が off (グループ minimum の既定) なのに、それを要る道具が on です: windowsAgy (…)`」と出して止まります (`dotfiles check`・`dotfiles apply` とも終了コード 2)。入っている Chrome は消しません (runner が見なくなるだけ)。雛形 `win/templates/host.minimum.toml`・`win/README.md` の「ホストの値」「Antigravity (agy)」「Google Chrome」・`nix/groups.md` を新しい既定に合わせました。

- **ハブの panel の Q&A に、本筋を崩さずに答える skill `pjp-hc-hub-panel-qa` を足しました。** ハブの会話で、ユーザーが本筋の横から問うたときに `/pjp-hc-hub-panel-qa <問い>` で呼び、答えを panel (herdr-app の mod `pjp-hub-panel`) の Q&A の節にだけ書きます (子を立てない・repo を直さない・チケットの待ちを変えない)。前の項目への追いの問いは、新しい項目にせず同じ項目に書き足します。配るのは `pjp-hc-hub` と同じホスト (Linux は `herdrCore`・Windows は `herdrHub`) です。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **細かな不具合を直しました。** setup の手順 `bootstrap-agent-skills` の script が実行の mode を持たず、`~/dotfiles/setup --self-update --update` で「実行できません」と落ちていたのを直し、`nix/scripts/` の `*.sh` の mode を CI で確かめるようにしました。go が mise の shim のマシンで、手順 `bootstrap-cc-pages` のビルドが cc-pages の clone の `mise.toml` を trust していないと落ちていたのを、そのビルドの間だけ trust して直しました。子に Claude in Chrome を使わせる手順 (`pjp-hc-child` の `references/chrome.md`) に、金融系のサイトは最後にログアウトを押して確かめてからタブを閉じる決まりを足しました。

### 移行手順 (Migration)

ホストの値を書き換えずに済むホストでは、いつもの更新だけで揃います。

1. **更新の実行**:
   - Linux・WSL・macOS (bash):
     ```sh
     ~/dotfiles/setup --self-update --update
     ```
   - Windows (PowerShell): **v1.1.0 以前から使っている PC は、初めの 1 回を `dotfiles --self-update` (apply を付けない) にしてから** `dotfiles --self-update apply` を打ちます。開いている `dotfiles` 関数が呼ぶ self-update の script は pull する前の古いもので agent-skills を知らないので、初めから `dotfiles --self-update apply` を打つと、その apply では agent-skills へ移した公開の skill 8 個が片付けられたまま置かれません (もう一度 `dotfiles --self-update apply` を打てば揃います)。
     ```powershell
     dotfiles --self-update
     dotfiles --self-update apply
     ```
2. **ホストの値の見直し** (当たるホストだけ):
   - Windows の設定グループ minimum で `windowsAgy = true` にしているホストは、`[tools]` に `windowsChrome = true` も書きます (`windowsNodejs = true` と同じく)。書かないと `dotfiles check`・`dotfiles apply` が「`[tools] windowsChrome が off (グループ minimum の既定) なのに、それを要る道具が on です`」と出して終了コード 2 で止まります。
   - Windows のホストの値に `[runner] enable` が残っていれば、行を消します (`[runner] min_version` は残せます)。残っていても止まらず、check と apply が「やめた設定」と警告します。
   - Nix のホスト (`nix/hosts/*.nix`・ローカル flake) に `dotfiles.wsl.windowsFiles` の行が残っていれば消します。残っていても評価は止まらず、「はやめました」と警告します。
3. **Codex CLI の hook の信頼**: Codex CLI を使うマシンでは、足した念押しの hook を Codex の `/hooks` で信頼すると動きます。
4. **要らなくなったものの片付け** (任意): agent-skills の Claude Code の plugin `pjp` は、dotfiles のマシンでは入れません (同じ skill が 2 つ並びます)。claude.ai/code に作った cloud の環境が要らなければ、claude.ai/code の環境の設定で消します。

## 1.1.0 — 2026-12-08

- **herdr-app の「会話の木」(`pjp-convo-tree`) を開いているときのみ、`Ctrl+Alt+↑↓` で root 上下移動・`Alt+↑↓` で子等も含めた item 上下移動ができるようにしました。** `win/herdr-app/keys.json` の `layout:pjp-main` に 4 キー (`pjp-sidebar-tabs.root-prev` / `.root-next`・`.item-prev` / `.item-next`) を追加し、サイドパネル上端に常駐する `pjp-sidebar-tabs` が表示中タブを見て振り分けます (会話の木表示中のみ `pjp-convo-tree` へ委譲し、Spaces・Agents 等の別タブ表示中は既存の `space.prev/next`・`agent.prev/next` へフォールバックします。`global` の割り当ては残るため `main` レイアウトにも影響しません)。上下端はループし、「その他」節は開いているとき (または rail 最小化時) のみ対象になります。`Alt+↑↓` は展開中で表示ペインを持つ space 行と `sub` 行 (ペインの無い端末) をスキップし、隠れた `panel (まとめ)` ペイン等からのフォールバックにも対応します (`Ctrl+Shift+B` でサイドバーを完全非表示にしている間は発火しません)。説明は `win/README.md` の「herdr-app のキー」「サイドパネルのタブ (pjp-sidebar-tabs)」「会話の木 (pjp-convo-tree)」、設計は dotfiles-private の ADR 144 (`docs/adr/144_*`) 補記です。

- **herdr-app の `pjp-worktree-remove` で、PowerShell の UTF-8 出力統一・worktree 配下の Claude Code 裏セッション停止・削除失敗時の CWD 保持プロセス案内を追加しました。** 削除前に同じ machine の `$HOME/.claude*` の `daemon/roster.json` から worktree 配下の生きた Claude Code 裏セッション (`background`) も確認一覧へ出して `claude stop <id>` で安全に停止し (休止中の daemon は起こさず会話履歴も保持)、Windows の `powershell.exe` を BOM 無し UTF-8 に揃えて文字化けを防ぎ、最終試行でも消せないときだけ worktree 配下を握る自ユーザーの `プロセス名 (PID)` をエラー文に添えます (`win/README.md` の「herdr-app のキー」・dotfiles-private の ADR 149)。

- **herdr-app の会話の木 (`pjp-convo-tree`) に、`~/h` の新規 worktree の space を初期状態から載せるようにしました。** これまで `label pjp.role=hub` (`pjp mark name` が付ける) が付く前の `~/h` worktree は畳んだ節「その他」に入っていましたが、生きている端末が 1 つ以上あり、`space.folder` が worktree 配下の `h/<名前>` (既定 `~/.herdr/worktrees/h/<名前>`、および `settings.json` の `worktrees.directory` 配下) に一致する space も根の群 (`~/h` / `<machine> · ~/h`) へ `spaces()` 順で並べるようにしました。本体の `~/h`・他 repo の worktree・端末がすべて終了した space・既に別の木に入れ子になっている space は対象外です (`win/README.md` の「会話の木 (pjp-convo-tree)」)。

- **op-reason を v0.11.0 に上げ、Windows の導入方式を Per-User MSI インストーラー (`op-reason-windows.msi`) 既定へ移行しました。**
  - `win/op-reason/Install-OpReason.ps1` の既定導入方式を Per-User x64 MSI インストーラー (`op-reason-windows.msi`、管理者権限・UAC 不要、既定 Feature `ADDLOCAL=Core,PathExe,StartMenuShortcut`) へ切り替えました。ピン留めした MSI の SHA-256 を検証後に `msiexec /i ... /qn` で `%LOCALAPPDATA%\Programs\op-reason` へ導入し、ユーザーの `PATH` 末尾への自動追加・スタートメニューの `op-reason` ショートカット (`op-reason.exe --settings`)・「インストールされているアプリ」への登録を行います。配置後は `Tree` ハッシュも検証します。配置先パスは従来と同じため、WSL の `OPREASON_EXE` や SSH の理由の hook (`claude-hook`・`codex-hooks`・`agy-hooks`) はそのまま動作します。
  - **既存 zip 環境からの自動移行**: 既存の `%LOCALAPPDATA%\Programs\op-reason` が zip 展開 (MSI 登録なし) の場合は、① 承認ダイアログ表示中または管理外の `op-reason.exe` が動いていれば止めずに安全中断 → ② 管理下の SSH 中継が動いていれば安全停止 (`--settings relay stop` 等) → ③ 旧ディレクトリを隣 (`op-reason.old-<PID>`) へバックアップ退避 → ④ `msiexec /i ... /qn` 導入と `Tree` 検証 (失敗時は部分生成物を掃除してバックアップから自動復元ロールバックし、ログとフォールバック手順を案内) → ⑤ バックアップ削除と SSH 中継の再開・設定の順で自動移行します。
  - **Smart App Control (SAC) フォールバックとホスト設定 `[opReason]` 拡張**: 未署名 `op-reason.exe` や未署名 MSI が SAC に止められる環境向けに、`Install-OpReason.ps1` に `-PowerShellEntry` (`PathPowerShellEntry` Feature を追加して `powershell-entry` をユーザー `PATH` 先頭へ登録) と `-Method zip` (`op-reason-windows.zip` 展開方式へのフォールバック。既存 MSI 登録があれば先にアンインストール) を追加しました。あわせて `win/runner` のホスト設定 `[opReason]` に省略可能な `installMethod = "msi" | "zip"` (既定 `"msi"`) と `powershellEntry = true | false` (既定 `false`) を追加しました (既存のホスト定義は変更不要でそのまま MSI 既定へ移行します)。
  - **WSL 側の同期**: `nix/pkgs/op-reason/default.nix` を `0.11.0` (`x86_64-linux`・`aarch64-linux`) に更新しました (`win/README.md` の「op-reason」・`nix/README.md` の「op-reason の新しい版を出したとき」)。

- **op-reason を 0.10.0 に上げ、SSH の中継を使うホストの Claude Code・Codex CLI・Antigravity (`agy`) に op-reason の SSH の理由の hook (`op-reason --hook claude|codex|agy`) を登録するようにしました。**
  - WSL の実行ファイル (`nix/pkgs/op-reason/`) と Windows の zip (`win/op-reason/Install-OpReason.ps1`) を同じ版にしました。0.10.0 の `op-reason-ssh` は呼び出しの事実を `ssh.exe` の環境でなく頭の引数 `-o#OPREASON_SSH_CALL=<base64>` で渡すので、**SSH の中継を使うホストでは Windows の `dotfiles apply` を先に、WSL の `setup --update` を後に**流してください (前の中継は WSL からの ssh を `op-reason-ssh` を通らないものとして聞きます)。中継を使わないホストはどちらが先でも構いません。
  - hook は、理由 (`OPREASON_SSH_REASON`) の無いコマンドの頭に tool の説明を理由として付け (Codex は説明の欄が無いので付けません)、ssh が見えるコマンド (`ssh`・`scp`・`rsync` の `<host>:`・`git push` など) に理由が無ければ止め、`hc exec` に `--env` で理由を渡します。登録するのは SSH の中継を使うホスト (WSL は `dotfiles.opReason.sshRelay.enable`、Windows はホストの値の `[tools] opReasonSshRelay`) だけで、ほかのホストでは前に登録したものを外します。Linux は setup の `bootstrap-claude-hook.sh`・`bootstrap-codex-hooks.sh`・`bootstrap-agy-hooks.sh` が `~/.local/state/dotfiles/op-reason.json` の新しい欄 `hook` を読んで登録し、Windows は runner の手順 `claude-hook`・`codex-hooks`・`agy-hooks` が登録します。Codex に足したときは、Codex の `/hooks` で信頼し直してください。
  - hook の設定 `hook.json` (`nix/files/op-reason/hook.json`。forward は `hc exec` だけで、`--env` を受けない `hc run` は書きません。`ssh-commands` に `pf`) を、Linux は `~/.config/op-reason/hook.json` (op-reason を入れるマシン)、Windows は `%LOCALAPPDATA%\op-reason\hook.json` (手順 `files`) に置きます。
  - Claude の hook `ssh-agent-notice.sh` は、op-reason の hook を登録したマシンでは、その hook が止める呼び出しで黙り、ほかは説明を「理由 (Bash の説明から)」として知らせるようにしました (次から理由を付けるよう Claude に足す 1 文は出しません)。手順と確かめ方は `nix/README.md` の「SSH の呼び出しに理由を付けるフック」と `win/README.md` の「op-reason の SSH の理由の hook」です。

- **Windows の Antigravity CLI (`agy`) の `/browser` 機能に必要な前提を runner と設定グループに組み込みました。**
  - 版を固定しない winget のアプリとして Node.js (LTS) (`OpenJS.NodeJS.LTS`、`-Command npx`、machine スコープで UAC の確認あり) を入っていなければ入れる手順 `nodejs` と道具の switch `windowsNodejs` (`dotfiles.wsl.windowsFiles.nodejs.enable`。**all で on、minimum では off**) を追加しました。
  - `windowsAgy` に runner 側の依存 (`runnerRequires`) として `windowsNodejs` (`npx` 経由で Chrome DevTools MCP を起動する) と `windowsChrome` (ローカルの Google Chrome (v144+) へ接続する) を追加しました。
  - Chrome のリモートデバッグ有効化 (`%LOCALAPPDATA%\Google\Chrome\User Data\Local State` の `devtools.remote_debugging.user-enabled`) を読み取り専用で確認する手順 `agy-browser` (order 50、`windowsAgy`) を追加しました。未有効・不在・破損時は ⚠ と `[段 3: 人]` の ※ で、Google Chrome から `chrome://inspect/#remote-debugging` にアクセスしてリモートデバッグを ON にする手順を案内します (`win/README.md` の「winget のアプリ」「Antigravity (agy)」)。

- **Windows Terminal が「既定のプロファイルが見つかりませんでした」と出す不具合を直しました。** bootstrap が管理者の PC で入れる 7.6 (LTS) の MSIX の pwsh (package `Microsoft.PowerShell-LTS`) は、Windows Terminal の pwsh の profile の生成が見ないので、`defaultProfile` の `{574e775e-4f2a-5b96-ac1e-a2962a402336}` の profile が作られていませんでした (新しいタブが `C:\Windows\System32` で始まり、starship の走査が時間切れになっていました)。pwsh の profile を dotfiles が JSON fragment (`win/windows-terminal/fragments/pwsh.json`。`commandline` は `pwsh.exe` で、MSIX でも MSI でも動く) で置き、`win/manifest.toml` で `%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\dotfiles\pwsh.json` へ配ります。`managed.json` の `defaultProfile` をその profile の GUID (`{8f7d9b5a-0d26-5d3e-adf0-6567cbedf5e8}`) にし、pwsh の profile が 2 つ並ばないよう `disabledProfileSources` で Windows Terminal の pwsh の profile の生成を止めました。`initial.json` は object の配列 (初期値が幾つも) も書けるようにし、前の既定 (`{574e775e-…}`。Windows Terminal が pwsh の profile を作れた PC の初期値でもある) を書いた記録の無い PC でも、衝突にせず移ります (WSL の `bootstrap-windows-terminal.sh` と runner の `terminal` の両方。`win/README.md` の「Windows Terminal」)。

- **入れたばかりの exe の版を、読めなければ少し待って読み直すようにしました。** 初めて起こす exe は、Windows の走査 (Defender など) で起こせない・遅れることがあり、新しい PC の初めての `dotfiles apply` で、入れた直後の版を読めずに ⚠ になる・入れるのを断ることがありました。winget の portable で入れる道具 (`ntn`・`ghq`・`fzf` など。`win/winget/WingetPortable.ps1`) は、入れた後に版を読めなければ 5 秒待って 2 回まで読み直し、herdr-app と herdr-core (`win/herdr-app/Install-HerdrApp.ps1`) は、落とした exe の版を読む待ち時間を 10・30・60 秒と延ばして 3 回まで読みます (読めなければ「版を読めない」と出して入れません)。

- **Windows の runner の締めの表の ※ の行に、誰が直すかの段の印 (`[段 1: コマンド]`・`[段 2: 画面]`・`[段 3: 人]`) を付けました。** 段 1 はコマンドで済む (Claude Code が流してよい)、段 2 は設定の画面でだけ変えられる (Claude Desktop の computer use か人の手)、段 3 は初めから人の手 (秘密の値・UAC の「はい」・再起動・組織の管理者に聞く) です。行の末尾には、その行の ※ のうちいちばん人の手が要る段を出します。まず新しい PC の流れで出る ※ (`onedrive-removal`・`privacy-user`・`privacy-machine`・`power`・`wsl`・`openssh`・`claude-desktop`、Windows にしか無い設定の手順の直し方と再起動の行、`-Check` の打ち方、UAC の確認が残ったときの行) に付けました。Claude Desktop の仮想マシン プラットフォームを on にする ※ は、コマンド (段 1) と再起動 (段 3) の 2 行に分けました (`win/README.md` の「runner を流す」)。Claude Desktop のシステムトレイ・スタートアップ時に実行の行の ※ には、Claude の設定の開き方 (☰ → ファイル → 設定 (Ctrl+カンマ)) と、左の一覧で「デスクトップアプリ」を選ぶ一手 (設定の窓は前に開いていた節で開く) も添えました。

- **Windows の runner に、プライバシーの設定を共有しない側に揃える手順を 2 つ足しました (道具の switch `windowsPrivacy`。all で on、minimum では off)。** 新しい PC のセットアップ (OOBE) の「デバイスのプライバシー設定の選択」で選ぶものと、その仲間のオンライン音声認識を、Windows の「設定」のトグルが書く値で off にします (OOBE の画面では何を選んでもよい)。このユーザーの値 (`privacy-user`。手書き入力とタイピングの改善・エクスペリエンスのカスタマイズ・広告 ID・オンライン音声認識。HKCU で、UAC は出ない) と、PC 全体の値 (`privacy-machine`。位置情報サービス (アプリへの許可の値)・デバイスの検索・診断データを必須だけに。HKLM で、UAC の確認が 1 回出る) に分けて揃えます。管理者の権限で動いていれば PC 全体の値も直に書き、管理者でない SSH の会話では PC 全体の値を揃えずに知らせます。組織の管理 (グループ ポリシー・MDM) の値は書かず、共有する側に決まっていれば書かずに知らせます。「設定」の「位置情報サービス」のトグルは、書いても Windows が戻すので書かずに読み、on なら「設定」の画面で切る手順を ※ で知らせます (締めの表で「揃えた」と出しません)。書く前の値を `%LOCALAPPDATA%\dotfiles\state\privacy.previous.json` に残し、戻し方は README にあります。PowerShell の `Set-Privacy [-Scope User|Machine] [-Check]` でも流せます (`win/README.md` の「プライバシーの設定」)。

- **Windows の runner に、WSL を入れる手順 `wsl` と、github.com の SSH のホスト鍵を `known_hosts` に足す手順 `ssh-known-hosts` を足しました。** `wsl` (道具の switch `windowsWsl`。all で on、minimum では off) は、WSL が無ければ (`%ProgramFiles%\WSL\wsl.exe` が無い) System32 の `wsl.exe` を UAC で昇格させて `wsl --install --no-distribution` を流し (効くのは再起動の後。runner は再起動せず「再起動で効く」の ⚠ を出す。WSL が無いのに、ほかの更新で再起動を待っていれば入れずに知らせる)、distro が無ければ昇格せずに `wsl --install --distribution <distro> --name <名前> --no-launch` で入れます。distro と名前はホストの値の新しい `[wsl]` (`distribution`・`name`。書かなければ `Ubuntu-24.04` を `u24`) で、初めてのユーザーを作るのは手作業 (`wsl -d <名前>`) です。`ssh-known-hosts` (`pjpPrivateRepos`。`ssh-config` と同じ) は、GitHub が公開しているホスト鍵 (`win/openssh/github-known-hosts`。`github.com` と、443 番でつなぐときに ssh が引く `ssh.github.com`・`[ssh.github.com]:443`。指紋は試験が公開の値と突き合わせる) のうち `%USERPROFILE%\.ssh\known_hosts` の同じ鍵の行が受け持っていないホストの行だけを足し、2023 年に替えた前の RSA の鍵が残っていれば ⚠ で `ssh-keygen -R github.com` を案内します。PowerShell の `Install-Wsl [-Check]` でも流せます (`win/README.md` の「WSL」「github.com の known_hosts」)。

- **Windows の runner に、新しい PC の手作業だった Windows の設定を揃える手順を 4 つ足しました (道具の switch はどれも all で on、minimum では off)。** 電源とスクリーンセーバー (`power`。`windowsPower`。電源につないだときの画面を消す・スリープ・休止状態までの時間と、スクリーンセーバーなしを、ホストの値の新しい `[power]` (`monitorOffMinutes`・`sleepMinutes`・`hibernateMinutes`・`screenSaver`。書かなければ 120 分・300 分・しない・なし) に揃える)、日本語の入力方式を Google 日本語入力だけにする (`google-ime-only`。`windowsGoogleImeOnly`。Microsoft IME を外す。Google 日本語入力が入っていなければ外さない)、既定の文字コードを UTF-8 にする (`utf8-locale`。`windowsUtf8Locale`。HKLM の ACP・OEMCP・MACCP を 65001 に。UAC の確認が 1 回出て、効くのは再起動の後。runner は再起動せず「再起動で効く」の ⚠ を出す。書く前の値を残し、戻し方は README)、OneDrive を外す (`onedrive-removal`。`windowsOneDriveRemoval`。このユーザーに入ったものだけを外し、UAC は出ない。アカウントをリンクしている・フォルダーをバックアップしている・PC 全体に入っているときは外さずに知らせる) です。PowerShell の `Set-Power`・`Set-GoogleImeOnly`・`Set-Utf8Locale`・`Remove-OneDrive` (`-Check` で確かめるだけ) でも流せます (`win/README.md` の「電源とスクリーンセーバー」「Microsoft IME を外す」「UTF-8 の既定の文字コード」「OneDrive を外す」)。

- **Windows の runner に MesloLGM Nerd Font を入れる手順 `nerd-font` を足し、Windows Terminal の既定の profile を PowerShell 7 に、字体をその Nerd Font にしました。** 字体は Nerd Fonts の Release の `Meslo.zip` (v3.5.1) を落とし、zip と中の 4 つ (`MesloLGMNerdFont-Regular`・`Bold`・`Italic`・`BoldItalic`) の SHA-256 を確かめてから、このユーザーの字体として入れます (`%LOCALAPPDATA%\Microsoft\Windows\Fonts` と HKCU の登録。UAC の確認は出ません)。starship がどのホストにも入るので、**minimum でも on** です (switch はありません)。Windows Terminal は `win/windows-terminal/managed.json` に `defaultProfile` (`{574e775e-4f2a-5b96-ac1e-a2962a402336}`。Windows Terminal が pwsh の profile に入れ方 (MSIX・MSI) によらず振る GUID) と `profiles.defaults.font.face` を足しました。新しい PC では pwsh を入れる前に Windows Terminal が `settings.json` を作り、`defaultProfile` が Windows PowerShell になるので、その初期値を `win/windows-terminal/initial.json` に書き、`settings.json` の値が初期値で記録が無ければ衝突にせず書き換えるようにしました (WSL の `bootstrap-windows-terminal.sh` と runner の `terminal` の両方。`--import` は初期値を取り込みません)。PowerShell の `Install-NerdFont [-Check]` で手でも確かめて入れられます (`win/README.md` の「Nerd Font」「Windows Terminal」)。

- **Windows の runner に、版を固定しない winget のアプリを「入っていなければ入れる」手順を 9 つ足しました。** Everything (`everything`)・7-Zip (`7zip`)・Notion のデスクトップ版 (`notion-app`)・Discord (`discord`)・OBS Studio (`obs-studio`)・Slack (`slack`)・ScreenToGif (`screentogif`)・Voicemeeter Banana (`voicemeeter`) と 1Password CLI (`op-cli`) です。道具の switch はアプリごとで (`windowsEverything`・`windowsSevenZip`・`windowsNotionApp`・`windowsDiscord`・`windowsObsStudio`・`windowsSlack`・`windowsScreenToGif`・`windowsVoicemeeter`。`dotfiles.wsl.windowsFiles.<アプリ>.enable`)、**all で on、minimum では off** です。1Password CLI は別の switch を持たず、op-reason と同じ `onePassword` で入れます (WSL の op の wrapper が Windows の `op.exe` を起こすため)。入っているかは `winget list --id <ID> --exact` (と 1Password CLI は PATH の `op`) で見て、入っていれば何もしません。版は固定せず (`winget pin`・新しい版の知らせにも載せない)、machine スコープのインストーラー (Everything・7-Zip・OBS Studio・Voicemeeter Banana と、winget が MSI を選んだときの ScreenToGif) は入れるときに UAC の確認が出ます。Voicemeeter Banana は入れた後に「再起動で効く」の ⚠ を出します (runner は再起動しません)。PowerShell の `Install-WingetApp -Id <ID> [-Check]` (`win/winget-app/Install-WingetApp.ps1`) で手でも確かめて入れられます (`win/README.md` の「winget のアプリ」)。runner の側は、Windows にしか無い手順を 1 つの約束 (`-Check` の終了コード 0・1・2・3) で流す型 `steps/ensure.rs` を足し、その表に並べました。

- **herdr-app の左のサイドパネルに、一番左の (既定で開く) タブ「会話の木」を足しました。** 新しい mod `pjp-convo-tree` (`win/herdr-app/mods/pjp-convo-tree/`。`herdr-app-mods` が配る) が、ハブの会話 (label `pjp.role=hub` の端末) の space から、その space のペイン (問い・端末。panel (まとめ) のペインと、前面が shell だけの空の端末は出さない) と、会話の agent が立てた子の space とそのペイン (孫も同じ) を 1 本の木に描き、どの会話の木にも入らない space は下の畳んだ節「その他」に出します。space の行の 2 行目・3 行目は pjp-spaces と同じ印と解説動画の行で、agent のペインは同梱の Agents と同じ状態の印 (回る印・点・輪・Needs you) です。agent を抜けて shell に戻った端末には、mod が hc の label `pjp.agent.last` に控えた最後の agent のアイコンと名前を半透明で出します。runner の `herdr-app-pjp-spaces` は、mod が置けていれば layout pjp-main の stack `sidebar-lists` の一番左に会話の木の子 (`convo`) を足して active にします (足した apply の後は、前に Spaces・Agents を選んでいた人も会話の木から始まります)。タブが 3 つになったので、`Ctrl+Alt+←→` は決まったタブを選ぶのをやめ、タブの mod `pjp-sidebar-tabs` に `prev`・`next` を渡して 1 つ左・右へ送るようにしました。pjp-spaces の印の計算は `marks.js` に分け、会話の木の mod に同じ中身の写しを置きます (herdr-app は mod のフォルダの外を import させないため。同じかは試験が見る)。試験は `win/herdr-app/pjp-convo-tree.test.mjs` (CI の `pjp-spaces`)、説明は `win/README.md` の「会話の木 (pjp-convo-tree)」、設計は dotfiles-private の ADR 144 (`docs/adr/144_*`)。

- **Windows の runner に、Google Chrome と 1Password のデスクトップアプリを「入っていなければ入れる」手順 `chrome`・`1password` を足しました。** どちらも版は固定せず (アプリが自分で上げる。`winget pin`・新しい版の知らせ・`skipped-versions.txt` にも載せない)、入っていれば何もしません。Chrome は winget の `Google.Chrome` (machine スコープの MSI。入れるときだけ UAC の確認が 1 回出る) で、`chrome.exe` が Program Files か `%LOCALAPPDATA%` にあれば winget 以外で入れたものも「入っている」とみます。1Password は winget の `AgileBits.1Password` の MSIX (このユーザーに入り、UAC は出ない) で、MSIX (`Get-AppxPackage`) か `1Password.exe` (旧来の exe・machine スコープの MSI) があれば「入っている」とみます。道具の switch は `windowsChrome` (`dotfiles.wsl.windowsFiles.chrome.enable`。**minimum でも既定で on**。入れたくないホストは `[tools]` に `windowsChrome = false`) と `windowsOnePassword` (`dotfiles.wsl.windowsFiles.onePassword.enable`。all で on。1Password を使う設定の `onePassword` とは別) です。PowerShell の `Install-Chrome`・`Install-1Password` (`-Check` で確かめるだけ) も足しました (`win/README.md` の「Google Chrome」「1Password」)。あわせて、ホストの要約の図で minimum の Windows の道具を「Windows のアプリ」の列に重ねて出さないようにしました。

- **`agent-selector` の effort と model の既定を、付けないのをやめて値で渡すようにしました。** 打ってすぐ Enter で、claude (`c`・`cs`) は `--effort high --model claude-opus-5-5`、codex (`x`) は `-c model_reasoning_effort="high" -m gpt-6.2-astra`、agy (`a`) は `--model gemini-4-neon-high` だけ (agy のモデル名が effort を含むので `--effort` は付けない) を付けます。「付けない」は各項目の先頭に残り、選ぶと今までどおり灰色の括弧で出て CLI の設定に任せます。あわせて選択肢を今の一覧に合わせました (codex のモデルを `gpt-6.2-astra`・`gpt-6.2-sol`・`gpt-6.1-terra`・`gpt-6.1-sol`・`gpt-6-luna` に替え、effort に `max`・`ultra` を足す。agy の一覧に無い `gemini-4-argon-high`・`gemini-3.8-flash-high` を外す)。herdr-app の prefix の mod の `Shift+G` が直に起こす claude も、同じ引数 (`claude --effort high --model claude-opus-5-5 --dangerously-skip-permissions`) にしました。選択肢と既定を各 CLI の今のモデルの一覧と月 1 回突き合わせる repo skill `pjp-agent-models-check` (`.claude/skills/`) を足しました。設計は dotfiles-private の ADR 143 (`docs/adr/143_*`)。

- **Claude Code の auto-compact の窓を、Opus 5.5 で 1M に固定するようにしました。** Claude Code が 1M のモデルで auto の窓の既定を 400k に下げ始めたので、`nix/files/claude/model-settings.json` (`claude-opus-5-5` の `autoCompactWindow` を `1000000`) を、setup の新しい手順 `bootstrap-claude-model-settings` (Linux) と runner の新しい手順 `claude-model-settings` (Windows) が `~/.claude/settings.json` の `modelSettings` に書きます。同じモデルのほかのキー (`effortLevel` など) とほかのモデルは残し、`~/.claude-<名前>` のアカウントにも symlink で効きます。起動時の「Autocompact now defaults to …」の選択は先に書いておいても出ますが、答えずに閉じても 1M のままです (`nix/README.md` の「auto-compact の窓を 1M に固定する」)。あわせて `pjp-hc-child` の「答えてよい範囲」と `pjp-hc-hub` に、この選択では Keep 1M を選んでよい (閉じてしまったら `/autocompact 1m` を `hc keys` で打つ) と書きました。

- **Windows の herdr の TUI (winget の `Herdr.Herdr`) をやめ、関わるものを外しました。** `win/herdr/` (`Install-Herdr.ps1`・`config.toml`・見送りの一覧・テスト)・manifest の 2 行・WSL の `bootstrap-windows-herdr.sh` と runner の手順 `herdr`・新しい版の知らせの `herdr` (`check-winget-version.sh`・`bootstrap-windows-pin-updates.sh`・runner の `pin-updates`・CI の `winget-versions` の job)・PowerShell の `h*` (function・alias と略語) と `Install-Herdr`・Windows の `%USERPROFILE%\.ssh\config` の `Host *` の `SetEnv PJP_SSH_CLIENT=%u@%L` を外しました。herdr-app・hc・herdr-app の mod と、on/off のホストの値 `windowsHerdr` (`dotfiles.wsl.windowsFiles.herdr.enable`) はそのままで、説明を herdr-app・herdr-core のものに直しました。runner と setup は winget の package も配ったファイル (`%APPDATA%\herdr\config.toml`・`Install-Herdr.ps1`) も消さないので、入れていた PC では `win/README.md` の「herdr の TUI をやめた」の手順で手で外してください。ssh の `config` は記録どおりなら次の apply で上書きされます。

- **旧 herdr (WSL・Linux の herdr の TUI と、そのハブ・子の仕組み) をやめ、関わるものを外しました。** systemd の見回り役 `pjp-dev-tracker-inbox`・setup の旧ハブの手順 `bootstrap-herdr-hub`・herdr の包みと ssh の agent の固定名の仕組み (`pjp-agent-link`・`~/.ssh/rc`・`pjp-agent-link-watch`・Linux の `SetEnv PJP_SSH_CLIENT`・starship の `custom.pjp_ssh_client`)・`~/.config/herdr/config.toml`・fish と bash の `h*` の abbr / alias・herdr の skill・herdr の pane の中だけの `FORCE_HYPERLINK`・`nix/scripts/check-herdr-keys.sh` と CI の手順を外し、hook (`ssh-agent-notice.sh`・`op-reason-guard.sh`)・`pjp hub hello`・`pjp hub bake`・`pjp pack`・公開の skill (`pjp-hc-child`・`pjp-hc-hub` ほか) から旧 herdr の道を外しました。`dotfiles.herdr.enable`・`dotfiles.devTracker.inbox.enable` は書いても評価を止めず、何もせずに「はやめました」と警告します (ホストのファイルから行を消してください)。`dotfiles.herdr.hub.enable` は Windows の runner だけが読みます (Linux では何もしない)。Windows の herdr-app・hc はそのままです (Windows の herdr の TUI は下の項で外しました)。ローカル flake の雛形から herdr の行を外したので、雛形の版の印が変わります (`pjp-dotfiles-local-flake-migrate` で移す)。手順と、switch の後に消えるもの・手で消すものは `nix/README.md` の「旧 herdr をやめた」。

- **新しいマシンの gh のログインを、最初から workflow の scope 付きにしました。** `nix/README.md` の新しいマシンの手順と、未ログインのときに script (`setup.sh`・`bootstrap-*.sh`・`git-gh`・`pjp-ghq-pull`・Windows runner の `claude-env` は Windows の bootstrap と同じ形) が出す案内を、写せる 1 行 `gh auth login --web -h github.com -p https -s workflow` (「Authenticate Git」の問いは n) にそろえ、Windows の bootstrap (`-Private`) が流す `gh auth login` に `--scopes workflow` を足しました。`.github/workflows/` を変える commit を、後から `gh auth refresh -h github.com -s workflow` せずに push できます。

- **`pjp-ghq-pull` を Windows に移植し、Windows バイナリを GitHub Release で配布するようにしました。** fetch の時間切れで git を孫ごと止める処理を、Unix は従来どおり `setsid`・`kill(-pgid)`、Windows は Job Object (`CREATE_SUSPENDED` で起こして job に入れてから再開。git は `CREATE_NO_WINDOW` の別 console) で書き分け、gitViaGh の事前確認の PATH 探索・前回の選択の置き場 (`%USERPROFILE%`)・絶対パスの判定を Windows でも通る形にしました。`nix/pkgs/pjp-ghq-pull` に tree hash (`PJP_GHQ_PULL_KEY`。`--version` の 2 行目 `key=`) 埋め込みと MSVC 静的 CRT リンク・`rust-toolchain.toml` を追加し、`.github/workflows/pjp-ghq-pull-release.yml`・`.github/release-artifacts.json`・`.github/workflows/release.yml` に登録しました。Windows runner に手順 `pjp-ghq-pull` (`release_bin::sync`。いつも on) を足し、CI の `win-runner` が Windows で crate の clippy と test を流します。公開の gate は repo の変数 `PJP_GHQ_PULL_PUBLISH` です。

- **`agent-selector` の Windows バイナリを GitHub Release で配布するようにしました。** `nix/pkgs/agent-selector` に tree hash (`AGENT_SELECTOR_KEY`) 埋め込みと MSVC 静的 CRT リンク・`rust-toolchain.toml` を追加し、`.github/workflows/agent-selector-release.yml`・`.github/release-artifacts.json`・`.github/workflows/release.yml` に登録しました。Windows runner の `agent-selector` 手順を `release_bin::sync` へ移行し、cargo / Build Tools の無い minimum PC でも Release から直接配置できるようにしました (旧 `claude-selector.exe`・旧控えの自動掃除を維持)。あわせて Pre-release 公開スクリプトを `.github/scripts/bin-release-publish.sh` に共通化しました。

- **既定のアカウント (`personal`・`work`) を、ホストの宣言 `dotfiles.claude.tokens.<名前>` で `claude setup-token` の token のアカウントにできるようにしました (Linux)。** 宣言したホストでは `claude-<名前>` が `~/.config/claude-accounts/<名前>.env` の token で起き、`claude-account` の `list` (種類が `token`)・`check`・`set-token`・`audit` もそのアカウントを token のアカウントとして扱います (`pjp token-push` もそのまま流せます)。宣言の無いホストと Windows の既定のアカウントは今までどおり subscription (`/login`) です。T3 Code を入れるホストの `t3` は宣言できません (評価で止まります)。

- **`agent-selector` で選んだコマンド行を、呼んだ shell (fish・bash・PowerShell) の history に入れるようにしました。** 略語 (`c`・`a`・`x` など) が呼ぶ `agent-selector` を shell ごとの function (fish・bash は `nix/pkgs/agent-selector/shell/`、PowerShell は `win/powershell/dotfiles.ps1`) にし、selector の新しい option `--emit-line <FILE>` で組み立てた 1 行を受け取って、history に入れてから shell が打ちます (上矢印で同じ組を打ち直せます)。bash は改行を含む行、PowerShell は CR を含む行を history に入れずに打ちます。非対話の shell・fish 4.0 より前・Windows PowerShell 5.1 (引数の渡し方が Legacy の PowerShell) では、今どおり selector が起こします。あわせて PowerShell の書き方の引用を直しました (`’` などの一重引用符も 2 つ重ね、`-` で始まり `.`・`:` を含む語と数に見える語を囲む)。

- **Windows のホスト定義キー `privateRepos` を `pjpPrivateRepos` へ改名し、`gh` 導入・ログイン用の `windowsGh` (`Install-Bootstrap.ps1 -Gh`) を分離しました。** `pjpPrivateRepos` は `windowsGh` に依存し、`pin-updates` の gate を `windowsGh` へ移したことで、社用アカウント等のみで `gh` を使う PC と pollenjp の private repo を使う PC を分けて管理できるようにしました。

- **`agy` と `codex` の `Ctrl+Enter` 即時送信キーバインドを Linux・Windows 共通で部分管理するようにしました。** `bootstrap-agy-keybindings.sh` / `bootstrap-codex-config.sh` (Linux) と runner の `agy-keybindings` / `codex-config` (Windows) で既存設定を保ったままキーバインドを揃えます。

- **`agent-selector` に起動後の任意引数追加機能 (`[+ args]` 項目と `+` キー) を追加しました。** 起動後に追加のフラグや引数をその場で足してからエージェントを実行できます。

- **公開 skill を 3 つ追加しました。** Windows ホストの値を `dotfiles-private` へ移す `pjp-dotfiles-register-win-host`、複数エージェント向けに repo を整備する `pjp-repo-multi-agent`、ローカル PC と `hc` 接続先全マシンへ dotfiles を並列適用する `pjp-dotfiles-apply-all` を追加しました。

- **`pjp-tools` の機能拡張・配布ツール更新・細かな不具合修正を行いました。** `pjp child` の自動選択に後回し (`[auto] last`) とディスク空き下限 (`min_free_disk_percent`) を追加し、ハブの hook (`pjp mark hook`) で `panel.json` 未記載の子・チケット・PR を通知するようにしました。あわせて `herdr-app` を 0.1.18・`herdr-core` を 0.1.22 へ更新し、Codex hook の Windows 引数クォート (`winquote`)・`hc` core の `gitViaGh` 環境対応・対話 PowerShell の `System32` 起動時ホーム移動・複数言語環境での `Set-GoogleImeOnly` 検出などを修正しました。

### 移行手順 (Migration)

#### op-reason v0.11.0 Per-User MSI への移行 (既存 zip 環境)

既存のホスト定義は変更不要です。通常どおり以下を実行すると、既存 zip 環境のバックアップ退避・MSI 導入・SSH 中継の再開まで自動で行われます (承認ダイアログ表示中や `op` 呼び出し中は止めずに中断するため、その場合は呼び出しが終わってから再実行してください)。

1. **自動移行の実行**:
   - Windows (runner 管理ホスト・PowerShell):
     ```powershell
     dotfiles --self-update apply
     # op-reason だけ先に試す場合:
     dotfiles apply --steps op-reason
     ```
   - WSL (`win/` 配布ホスト・bash):
     ```sh
     ~/dotfiles/setup --self-update --update
     ```
2. **移行の確認**:
   - PowerShell で状態を確認します (終了コード `0`・`導入方式 : msi (PATH・スタートメニュー)`・`固定した版 : 0.11.0 → そのまま` になっていれば完了):
     ```powershell
     Install-OpReason -Check
     ```
   - スタートメニューの「op-reason」ショートカットから設定ウィンドウが開けることも確認できます。
3. **`PATH` の反映 (端末再起動 / `wsl --shutdown`)**:
   - MSI が追加したユーザー `PATH` は、**新しく開く Windows 端末 (PowerShell / Windows Terminal / herdr-app 再起動後)** から有効になります。新しい PowerShell で以下を確認してください:
     ```powershell
     Get-Command op-reason
     op-reason --version   # op-reason 0.11.0
     ```
   - WSL の Windows 側 `PATH` にも反映したい場合は、PowerShell で `wsl --shutdown` を実行して WSL を再起動します (なお dotfiles の WSL `op` は `OPREASON_EXE` で直接指すため、`wsl --shutdown` 前でも動作します)。
4. **Smart App Control (SAC) 環境でのフォールバックとロールバック**:
   - **MSI は動くが `op-reason.exe` が SAC に止められる場合**: ホスト定義 (`win/hosts/<user>@<pc>.toml` または `%USERPROFILE%\.config\dotfiles\host.toml`) の `[opReason]` に `powershellEntry = true` を書き、`dotfiles apply --steps op-reason` (または PowerShell で `Install-OpReason -PowerShellEntry`) を実行してください。`<インストール先>\powershell-entry` がユーザー `PATH` の先頭に追加されます。
   - **未署名の MSI 自体が SAC に止められる場合 (`msiexec` が終了コード 1625 等で失敗)**: 自動移行が失敗した時点で旧 zip 環境は自動で復元 (ロールバック) されます。ホスト定義の `[opReason]` に `installMethod = "zip"` を書き、`dotfiles apply --steps op-reason` (または PowerShell で `Install-OpReason -Method zip`) を実行して zip 展開方式へ切り替えてください。
   - **MSI 導入後に手動で zip 方式へロールバックする場合**: ホスト定義の `[opReason]` に `installMethod = "zip"` を設定して `dotfiles apply --steps op-reason` (または `Install-OpReason -Method zip`) を実行すると、既存 MSI を自動アンインストールしたうえで v0.11.0 の zip 展開へ安全に切り替えます。
5. **WSL 側の同期**:
   - Windows と WSL でバージョンを揃えるため、WSL 側も更新します (v0.10.0 と v0.11.0 は payload・SSH 中継プロトコルが同じため、Windows・WSL のどちらを先に更新しても互換性があります):
     ```sh
     ~/dotfiles/setup --self-update --update
     op-reason --version   # op-reason 0.11.0
     ```

## 1.0.0 — 2026-12-01

- **Semantic Versioning (`v1.0.0`) と公式 2 層バイナリ配布を導入しました。** リポジトリ直下の `VERSION` と `nix/lib/version.nix` を版番号の正本とし、`~/dotfiles/setup --version` と `dotfiles-win version` で版を確認できます。CI はコミットごとの Pre-release (`win-runner-<key12>` / `pjp-tools-<key12>`) と、変更履歴・`release-manifest.json`・全配布バイナリを永久保存する公式 `v*` Release の 2 層で配布し、PC 側の launcher (`Invoke-DotfilesRunner.ps1`) と runner (`release_bin`) は第 1 段 (key12) 欠損時に第 2 段 (`v<VERSION>`) へフォールバックして `.sha256` と `key=` の一致を検証します。新規バイナリ配布の登録口として `.github/release-artifacts.json` を追加しました。
- **ホスト定義の最小バージョン検査 (`minVersion` / `min_version`) を導入しました。** Nix (`mkHome` の `minVersion` 引数および `dotfiles.minVersion` オプション) と Windows (`host.toml` の `[runner] min_version`) の両方で、未知キー検査より先に `VERSION` との比較を実行します。古い clone で新しいホスト定義を評価した際、紛らわしい未知キーエラーではなく更新コマンドを案内して停止します。
- **Nix `home-manager`・Windows `dotfiles-win` runner・`pjp-tools` の統合環境を `v1.0.0` ベースラインとして確定しました。** Linux / WSL / macOS の `home-manager` 管理、`minimum` / `all` の設定グループ、`dotfiles-win` バイナリ配布、`pjp-tools` バイナリ配布を 1 つのバージョン体系に揃えました。
- **3 つのコーディングエージェント (`claude` / `agy` / `codex`) の横断対応と設定・状態ファイルの中立化を完了しました。** 共通指示・skill・hook を 3 エージェント向けに実体ビルド配布し、`dotfiles.{privateSkills,devTracker,notion,agents}`・Windows `host.toml` の `[tools] privateSkills` / `[notion]`・`~/.local/state/dotfiles/` 配下の共通状態ファイルを中立名に統一しました (`agent-skills-private` リポジトリ構成に対応。旧キーと旧状態ファイル読み取りは `v1.x` 期間中、後方互換を維持します)。

### 移行手順 (Migration)

**自動移行 (推奨)**

通常は以下のコマンドで clone の更新と状態ファイル・設定の再生成が自動で行われます。

- Linux / WSL / macOS:
  ```sh
  ~/dotfiles/setup --self-update --update
  ```
- Windows (PowerShell):
  ```powershell
  dotfiles --self-update apply
  ```

**`~/.local/state/dotfiles/` の手動移行 (必要な場合のみ)**

自動適用前に旧状態ファイルを新しい中立名へ手動で移動・掃除したい場合は、以下を実行してください (存在しないファイルは無視されます)。

- Linux / WSL / macOS (bash):
  ```sh
  state_dir="${HOME}/.local/state/dotfiles"
  for pair in \
    "claude-notion.json:notion.json" \
    "claude-video-offer.json:video-offer.json" \
    "claude-heavy-jobs.json:heavy-jobs.json" \
    "claude-ssh-agent-notice.json:ssh-agent-notice.json" \
    "claude-iac-guard.json:iac-guard.json" \
    "claude-op-reason.json:op-reason.json" \
    "claude-skills-dir:agent-skills-private-dir"; do
    old="${state_dir}/${pair%%:*}"
    new="${state_dir}/${pair##*:}"
    if [[ -e "${old}" && ! -e "${new}" ]]; then
      mv "${old}" "${new}"
    fi
  done
  ```
- Windows (PowerShell):
  ```powershell
  $stateDir = Join-Path $env:USERPROFILE '.local\state\dotfiles'
  $pairs = @(
    @('claude-notion.json', 'notion.json'),
    @('claude-video-offer.json', 'video-offer.json'),
    @('claude-heavy-jobs.json', 'heavy-jobs.json'),
    @('claude-ssh-agent-notice.json', 'ssh-agent-notice.json'),
    @('claude-iac-guard.json', 'iac-guard.json'),
    @('claude-op-reason.json', 'op-reason.json'),
    @('claude-skills-dir', 'agent-skills-private-dir')
  )
  foreach ($p in $pairs) {
    $old = Join-Path $stateDir $p[0]
    $new = Join-Path $stateDir $p[1]
    if ((Test-Path -LiteralPath $old) -and -not (Test-Path -LiteralPath $new)) {
      Move-Item -LiteralPath $old -Destination $new
    }
  }
  ```
