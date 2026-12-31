# win/

Windows 側のアプリの設定を置く場所。Windows 側の runner (`runner/`) が配る (WSL から `/mnt/c` 越しにコピーして配る形
([ADR 010](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/010_win_files_from_wsl_20260928T003933JST/README.md)) はやめた)。

新しい Windows で最初に流す bootstrap も置く ([後述](#bootstrap-新しい-windows-で最初に流す))。Windows の環境は Windows 側の runner
(`runner/`。Rust。[後述](#runner-windows-の側で確かめて揃える)) で作る (経緯は [ADR 058](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/058_win_runner_bootstrap_20261115T225331JST/README.md) と
dotfiles-private の ADR 060 (`docs/adr/060_win_runner_core_*`)・ADR 064 (`docs/adr/064_win_w02_claude_skills_hub_*`)・ADR 065
(`docs/adr/065_win_claude_config_*`)・ADR 066 (`docs/adr/066_win_git_config_*`)・ADR 068 (`docs/adr/068_win_herdr_app_mods_*`)・ADR 070
(`docs/adr/070_win_herdr_app_keys_*`)・ADR 072 (`docs/adr/072_win_herdr_app_pjp_spaces_*`)・ADR 090 (`docs/adr/090_win_claude_t3_launch_args_*`))。

Windows の手順は、ホストの値 (dotfiles-private の `win/hosts/*.toml` か手元の `%USERPROFILE%\.config\dotfiles\host.toml`) に従って runner が揃える
(WSL の setup が Windows へ配る道はやめた。[WSL の setup から移ったホスト](#wsl-の-setup-から移ったホスト))。Windows の手順は PowerShell の
`dotfiles --self-update apply` (Windows の clone を進めてから `dotfiles apply`。[clone を進める](#clone-を進める-dotfiles---self-update)) で揃え、
`dotfiles check` で確かめる (固定した版より新しい版の知らせもここに出る)。手で打つ手順は、`dotfiles apply --steps <id> --force`・`dotfiles import <id>`・
PowerShell の `Install-*`。

| ファイル | 置き先 (Windows) | 中身 |
| --- | --- | --- |
| `pins.json` | `%USERPROFILE%\.config\powershell\pins.json` | Windows 側の固定版・SHA-256 の正本 (SSOT)。OpenTofu (`tofu/modules/base/locals.tf`)・PowerShell (`pins/WinPins.ps1` を経由した各 `Install-*.ps1`)・Rust (`runner/`)・bash (`nix/scripts/check-winget-version.sh`・`check-gcloud-version.sh`) のすべてが標準 JSON パーサで読む (`bootstrap` は clone 前に単体実行するため `bootstrap/Install-Bootstrap.ps1` に残し、`claude-code`・`codex`・`herdr-app`・`herdr-core` は Linux と共有するため `nix/pkgs/*/releases.json` に残す) |
| `pins/WinPins.ps1` | `%USERPROFILE%\.config\powershell\WinPins.ps1` | 各 `Install-*.ps1` が `pins.json` を読むための共通補助。明示 `-PinsFile` → リポジトリ内の親 `win/pins.json` → 同一ディレクトリ `pins.json` → 配布先 `%USERPROFILE%\.config\powershell\pins.json` の順に解決するため、リポジトリ内でも配布先の単体実行でも動く |
| `bootstrap/Install-Bootstrap.ps1` | (配らない。新しい Windows で URL から落として流し、clone した後は clone の中のものを流す) | 新しい Windows で最初に流す setup。Git for Windows・PowerShell 7 を固定した版で入れ、public な dotfiles と agent-skills を Windows の ghq に clone し、ホストの値の雛形を写す。`-Gh` は GitHub CLI とそのログインを足す。`-Rust` は runner を手元で build する Visual Studio Build Tools・rustup (MSVC の host) を足す (`-Gh -Rust` で併用可)。`-Private` は `-Gh`・`-Rust` を含み、dotfiles・dotfiles-private・agent-skills-private を clone する。`-Upgrade` は、入っている Git for Windows (と `-Gh`・`-Private` では GitHub CLI) が固定した版より古ければ上げる (runner の手順 `bootstrap` が流す) ([後述](#bootstrap-新しい-windows-で最初に流す)) |
| `templates/host.minimum.toml` | (配らない。`-Private` 以外の bootstrap が `%USERPROFILE%\.config\dotfiles\host.toml` に写す) | runner のホストの値の雛形 (設定グループ minimum だけの値)。pollenjp の private な repo を取らない PC (社用アカウントだけで gh を使う PC を含む) のホストの値になる ([ホストの値](#ホストの値)) |
| `runner/` | (配らない。CI が key ごとの GitHub の Release に置いた exe を、`dotfiles` 関数が clone に合うものを落として起こす。合う exe が無ければ clone の中で `cargo run` で build する。[runner の exe (Release)](#runner-の-exe-release)) | Windows 側の runner (Rust の `dotfiles-win`)。`dotfiles check` で確かめ、`dotfiles apply` で揃える ([後述](#runner-windows-の側で確かめて揃える)) |
| `orca/keybindings.json` | `%USERPROFILE%\.orca\keybindings.json` | Orca のキーバインド (tab の移動を `Ctrl+↑↓` と `Ctrl+Tab`・`Ctrl+Shift+Tab` にし、`Ctrl+W` を端末へ渡す。worktree の移動を `Alt+↑↓` にする。Quick Commands のメニューを `Ctrl+Q` で開く。[後述](#orca-の-keybindingsjson)、[TKT-25](https://app.notion.com/p/Orca-worktree-Ctrl-Alt-Ctrl-Ctrl-W-3e779149a66f8177809ac8632bf68b2c)) |
| `orca/Install-Orca.ps1` | `%USERPROFILE%\.config\powershell\Install-Orca.ps1` | Orca (`stablyai/orca` の desktop app) を winget の `StablyAI.Orca` (per-user) で、固定した版で入れる (入っていないときだけ。UAC は出ない。入れた後は Orca が自分で上げ、入っている版の方が新しくても下げない)。PowerShell の `Install-Orca` から呼ぶ。入れるのは runner の `orca` で、ホストの値の `[tools] windowsOrca = true` (minimum では既定で false、all では true) のマシンだけ ([後述](#orca)) |
| `powershell/dotfiles.ps1` | `%USERPROFILE%\.config\powershell\dotfiles.ps1` | PowerShell の共有設定 (System32 で起動した対話の PowerShell をホームへ移す [始まりの場所](#始まりの場所)、Claude Code の alias、`e` = `exit`、それらの略語を入力行の中で広げる PSReadLine の割り当て、入力行の Vi モード (挿入モードの bash に似たキー (Alt+f・Alt+b・Ctrl+w・Alt+d・Ctrl+a・Ctrl+e・Ctrl+k・Ctrl+u) と、モードを示すカーソルの形)、ghq の repo を fzf で選んで移る `cdrepo`、runner を流す `dotfiles` (`dotfiles --self-update` は clone を進めてから))。`$PROFILE` から読む ([後述](#powershell)、[TKT-77](https://app.notion.com/p/PowerShell-profile-dotfiles-win-herdr-alias-h-hss-hls-Windows-3ef79149a66f817abc28dd3fa5241903)) |
| (`nix/files/starship.toml`) | `%USERPROFILE%\.config\starship.toml` | starship のプロンプトの設定。Linux の home-manager も同じファイルを `~/.config/starship.toml` に置くので `nix/` に置き、manifest の `base = "nix"` で配る。sh で判定する custom module は Windows では出さない。starship 本体は下の `starship/Install-Starship.ps1` (runner の `starship`) が、`$PROFILE` の init の 1 行は runner の `starship-init` が入れる ([後述](#starship)) |
| `powershell/Invoke-DotfilesSelfUpdate.ps1` | (配らない。`dotfiles --self-update` が clone の中のものを呼ぶ) | `dotfiles --self-update` の中身。dotfiles・dotfiles-private・claude-skills の clone を gh の資格情報 (gh が無ければ資格情報なし) で fetch して fast-forward し、後ろの引数があればその後に runner に渡す。private な repo の clone が無いのは「このホストでは使わない」 ([後述](#clone-を進める-dotfiles---self-update)) |
| `openssh/Install-OpenSSH.ps1` | `%USERPROFILE%\.config\powershell\Install-OpenSSH.ps1` | Windows の OpenSSH を winget で固定した版に揃える。PowerShell の `Install-OpenSSH` から呼ぶ ([後述](#openssh)、[TKT-109](https://app.notion.com/p/winget-Windows-OpenSSH-win-3f179149a66f812fba25c6b2d6ce5d31)) |
| `herdr-app/claude-skill-head.md` | (配らない。runner の `herdr-app-skill` の手順が、`herdr-app --skill` の頭に足して `%USERPROFILE%\.claude\skills\herdr-app\SKILL.md` を作る) | herdr-app の Claude Code の skill の frontmatter と、作った版を書くコメント。hc の skill の頭は Linux と同じ `nix/pkgs/herdr-core/claude-skill-head.md` ([後述](#claude-skills-と-windows-のハブ-w0-2)) |
| `herdr-app/mods/pjp-hub-panel/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-hub-panel\` (herdr-app の home の `mods\`。manifest では配らず、runner の `herdr-app-mods` の手順が配る) | 自作の herdr-app の mod。ハブの Claude がユーザーに見せる panel (質問・チケットと進み具合と PR の木・問いへの答え (Q&A)・状況の説明・進み具合・一覧・図) ([後述](#herdr-app-の-mod)) |
| `herdr-app/mods/pjp-prefix/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-prefix\` (`herdr-app-mods` の手順が配る) | 自作の herdr-app の mod。旧 herdr の prefix (`Ctrl+K`) の小窓で、次の 1 キーで分割・タブ・worktree などの命令を流す ([後述](#herdr-app-のキー)) |
| `herdr-app/mods/pjp-worktree-remove/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-worktree-remove\` (`herdr-app-mods` の手順が配る) | 自作の herdr-app の mod。prefix の後の `d` と `Ctrl+Q` が開く小窓で、今の space の端末を全部止め、終わるのを待ってから space を閉じて worktree を消す ([後述](#herdr-app-のキー)) |
| `herdr-app/mods/pjp-sidebar-tabs/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-sidebar-tabs\` (`herdr-app-mods` の手順が配る) | 自作の herdr-app の mod。左のサイドパネルの上端に、ConvTree・MQ・Spaces・Agents を切り替えるアイコンのタブを描く (layout pjp-main の stack `sidebar-lists` の header。[後述](#サイドパネルのタブ-pjp-sidebar-tabs)) |
| `herdr-app/mods/pjp-convo-tree/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-convo-tree\` (`herdr-app-mods` の手順が配る) | 自作の herdr-app の mod。左のサイドパネルの一番左の (既定で開く) タブで、ハブの会話の space から、そのペインと、会話が立てた子の space を 1 本の木に描く (Spaces と Agents を合わせたもの。試験は `herdr-app/pjp-convo-tree.test.mjs`。[後述](#convtree-pjp-convo-tree)) |
| `herdr-app/mods/pjp-mq-sidebar/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-mq-sidebar\` (`herdr-app-mods` の手順が配る) | 自作の herdr-app の mod。左のサイドパネルの 2 番目のタブ (`MQ`) で、`pjp mq status --json` のキュー状態と release 専用ワーカー (`pjp.role=mq-worker`) の space・ペインを稼働中／完了残置で区別して一覧し、安全な操作 (`pause`・`resume`・`flush`・`tick`・`prune` と完了済みワーカーの `×`) を直接実行する (試験は `herdr-app/pjp-mq-sidebar.test.mjs`。[後述](#mq-サイドバー-pjp-mq-sidebar)) |
| `herdr-app/mods/pjp-attention-tray/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-attention-tray\` (`herdr-app-mods` の手順が配る) | 自作の herdr-app の mod。左のサイドパネル下部 (`sidebar-lists` 直下・`sidebar-footer` 直上) に全タブ共通で出す「要判断」トレイ (MQ 要判断 / 会話の要判断の 2 ブロック独立スクロール、0 件時は自動で `layout.hide` し縦幅 0px、ドラッグで高さ・占有率をその場で変更可、クリック即ジャンプ。試験は `herdr-app/pjp-attention-tray.test.mjs`。[後述](#要判断トレイ-pjp-attention-tray)) |
| `herdr-app/mods/pjp-nav-history/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-nav-history\` (`herdr-app-mods` の手順が配る) | 自作の herdr-app の mod。`work-bottom` (旧版 main は `work` 末尾 0px) に透明・無枠で常駐配置し、マウスサイドボタン (`back` / `forward`) で Space 単位の会話履歴を連続して戻る・進むする (サイドバー完全非表示時も有効。試験は `herdr-app/pjp-nav-history.test.mjs`。[後述](#履歴ナビゲーション-pjp-nav-history)) |
| `herdr-app/keys.json` | `%USERPROFILE%\.config\herdr-app\keys.json` の一部のキー (herdr-app の home。manifest では配らず、runner の `herdr-app-keys` の手順が書き足す) | herdr-app のキーのうち、dotfiles が持つキーだけ (space とタブの移動・prefix の `Ctrl+K`・worktree を消す確かめの小窓の `Ctrl+Q`・サイドパネルのタブを左右に送る `Ctrl+Alt+←→`) ([後述](#herdr-app-のキー)) |
| `herdr-app/keys.defaults.json` | (配らない。runner の `herdr-app-keys` の手順が読む) | herdr-app の既定の値のうち、dotfiles が上書きしてよいもの (`Ctrl+PageUp`・`Ctrl+PageDown` のタブの移動) ([後述](#herdr-app-のキー)) |
| `herdr-app/mods/pjp-spaces/` | `%USERPROFILE%\.config\herdr-app\mods\pjp-spaces\` と、同梱の `layouts\main.json` を写した `layouts\pjp-main.json` (manifest でも `herdr-app-mods` でも配らず、runner の `herdr-app-pjp-spaces` の手順が `herdrHub` のホストに置く) | ハブの herdr-app の mod (herdr-app の同梱の spaces を写したもの。写した元は `herdr-app/upstream/spaces/` に元のまま置き、試験は `herdr-app/pjp-spaces.test.mjs`)。sidebar の space の行の 2 行目にハブと子の印を出す (印の計算は `marks.js` に分け、ConvTree の mod `pjp-convo-tree` に同じ中身の写しを置く)。pjp-main は sidebar の spaces を pjp-spaces に替え、ConvTree・MQ・Spaces・Agents を上端のタブ (`pjp-sidebar-tabs`) で切り替える layout で、初めて置くときに表示する layout にする ([後述](#herdr-app-の印-pjp-spaces)) |
| `herdr-app/Install-HerdrApp.ps1` | `%USERPROFILE%\.config\powershell\Install-HerdrApp.ps1` | Windows の herdr-app (herdr の desktop app) と herdr-core を、dotfiles が固定した版で公式の install.ps1 と同じ置き場所に入れる・外す。自己更新の取得元を、固定した版だけを載せた手元のフィードに替える。PowerShell の `Install-HerdrApp` から呼ぶ。入れて揃えるのは runner の `herdr-app` で、ホストの値の `[tools] windowsHerdr` が on のマシン ([後述](#herdr-app)) |
| (`nix/pkgs/herdr-core/releases.json`) | `%USERPROFILE%\.config\powershell\herdr-releases.json` | herdr-app と herdr-core の固定した版と sha256。`Install-HerdrApp.ps1` が読む。Linux の home-manager も同じファイルを読むので `nix/` に置き、manifest の `base = "nix"` で配る ([後述](#固定した版を上げる)) |
| `powertoys/keyboard-manager/default.json` | `%LOCALAPPDATA%\Microsoft\PowerToys\Keyboard Manager\default.json` | PowerToys の Keyboard Manager の割り当て (CapsLock → F13 など)。エンジンが読む ([後述](#powertoys)、[TKT-139](https://app.notion.com/p/Windows-Google-dotfiles-win-3f679149a66f81b1a592d85d7300a62b)) |
| `powertoys/keyboard-manager/editorSettings.json` | `%LOCALAPPDATA%\Microsoft\PowerToys\Keyboard Manager\editorSettings.json` | Keyboard Manager の新しいエディタが持つ割り当ての一覧 ([後述](#powertoys)) |
| `powertoys/fancyzones/custom-layouts.json` | `%LOCALAPPDATA%\Microsoft\PowerToys\FancyZones\custom-layouts.json` の中のレイアウト | FancyZones のエディターの「カスタム」に登録したレイアウト。manifest では配らず、runner の `fancyzones` が uuid ごとに足す (PC にだけあるレイアウトには触らない。[後述](#fancyzones)) |
| `powertoys/fancyzones/layout-rules.json` | `%LOCALAPPDATA%\Microsoft\PowerToys\FancyZones\applied-layouts.json` の組と、`default-layouts.json` の横向きの既定 | ディスプレイの解像度から、あてるレイアウトを決める決まり。manifest では配らず、runner の `fancyzones` が横向きの既定を決まりの `default` にそろえ、テンプレートのままのディスプレイの組を決まりのレイアウトで埋め、組の無い仮想デスクトップに組を作る (手であてたものは残す。[後述](#ディスプレイへのあて方)) |
| `powertoys/fancyzones/managed.json` | `%LOCALAPPDATA%\Microsoft\PowerToys\FancyZones\settings.json` の一部のキー | FancyZones の設定のうち、dotfiles が持つキーだけ (今は「Windows スナップのオーバーライド」)。manifest では配らず、runner の `fancyzones` が書く ([後述](#fancyzones)) |
| `powertoys/Install-PowerToys.ps1` | `%USERPROFILE%\.config\powershell\Install-PowerToys.ps1` | Windows の PowerToys が入っていなければ winget で入れる。PowerShell の `Install-PowerToys` から呼ぶ ([後述](#powertoys-を入れる-winget)、[TKT-143](https://app.notion.com/p/winget-Windows-Google-PowerToys-Google-dotfiles-3f779149a66f817a8944c9e4e460383f)) |
| `google-japanese-input/` | `%USERPROFILE%\AppData\LocalLow\Google\Google Japanese Input\` | Google 日本語入力の設定とキー設定のテキスト (`config.txtpb`・`keymap.tsv`) と、公開してよい語のユーザー辞書 (`dictionaries/<名前>.tsv`)。manifest では配らず、組み立てて配る ([後述](#google-日本語入力)、[TKT-139](https://app.notion.com/p/Windows-Google-dotfiles-win-3f679149a66f81b1a592d85d7300a62b)) |
| `google-japanese-input/Install-GoogleJapaneseInput.ps1` | `%USERPROFILE%\.config\powershell\Install-GoogleJapaneseInput.ps1` | Windows の Google 日本語入力を winget で固定した版に揃える。PowerShell の `Install-GoogleJapaneseInput` から呼ぶ ([後述](#google-日本語入力を入れる-winget)、[TKT-143](https://app.notion.com/p/winget-Windows-Google-PowerToys-Google-dotfiles-3f779149a66f817a8944c9e4e460383f)) |
| (dotfiles-private の `ssh/*.ssh_config`) | `%USERPROFILE%\.ssh\config` と `config.d\` | ssh の接続先。manifest では配らず、runner の `ssh-config` がコピーする ([後述](#ssh-の設定)、[TKT-145](https://app.notion.com/p/Windows-OS-Windows-ssh-3f779149a66f81c4a2cff0233027c26e)) |
| `port-forward/Start-PortForward.ps1` | `%USERPROFILE%\.config\powershell\Start-PortForward.ps1` | ssh の Host と port の組を選んで port forwarding を張る。PowerShell 7 の `pf` から呼ぶ ([後述](#port-forwarding-pf)) |
| (dotfiles-private の `ssh/port-forward.toml`) | `%USERPROFILE%\.config\port-forward\hosts.json` | `pf` が出す port の組 (共有の組)。manifest では配らず、runner の `port-forward` が JSON にして置く ([後述](#port-forwarding-pf)) |
| `windows-terminal/managed.json` | Store 版の `settings.json` (`%LOCALAPPDATA%\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\`) の一部のキー | Windows Terminal の設定のうち、dotfiles が持つキーだけ (既定の profile (pwsh)・bell の音・字体 (MesloLGM Nerd Font))。manifest では配らず、runner の `terminal` がキーごとに書き足す ([後述](#windows-terminal)、[TKT-167](https://app.notion.com/p/Windows-Terminal-settings-json-dotfiles-bell-3fb79149a66f81e6a695c581b5ab5cef)) |
| `windows-terminal/initial.json` | (配らない。runner の `terminal` が読む) | Windows Terminal が `settings.json` を初めて作るときに書く値のうち、dotfiles が持つキーのもの (`defaultProfile` の Windows PowerShell と、Windows Terminal が作った pwsh の profile)。この値 (のどれか) なら、書いた記録が無くても衝突にせず書き換える ([後述](#windows-terminal)) |
| `windows-terminal/fragments/pwsh.json` | `%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\dotfiles\pwsh.json` | Windows Terminal の pwsh の profile (JSON fragment)。`managed.json` の `defaultProfile` がこの profile を指す ([後述](#windows-terminal)) |
| `nerd-font/Install-NerdFont.ps1` | `%USERPROFILE%\.config\powershell\Install-NerdFont.ps1` | MesloLGM Nerd Font (Nerd Fonts の Release の `Meslo.zip` の 4 つ) を、固定した版 (zip と中の 4 つの SHA-256 も固定) で、入っていなければこのユーザーに入れる (UAC は出ない)。PowerShell の `Install-NerdFont` から呼ぶ。入れるのは runner の `nerd-font` (いつも。minimum でも) ([後述](#nerd-font)) |
| `power/Set-Power.ps1` | `%USERPROFILE%\.config\powershell\Set-Power.ps1` | 電源 (電源につないだときの画面を消す・スリープ・休止状態までの時間) とスクリーンセーバーを、渡した値 (runner はホストの値の `[power]`) に揃える (管理者の権限は要らない)。PowerShell の `Set-Power` から呼ぶ。揃えるのは runner の `power` で、ホストの値の `[tools] windowsPower` が on (all で on) のマシンだけ ([後述](#電源とスクリーンセーバー)) |
| `google-japanese-input/Set-GoogleImeOnly.ps1` | `%USERPROFILE%\.config\powershell\Set-GoogleImeOnly.ps1` | 言語の一覧の日本語の入力方式を Google 日本語入力だけにする (Microsoft IME を外す。Google 日本語入力が入っていなければ外さない)。PowerShell の `Set-GoogleImeOnly` から呼ぶ。揃えるのは runner の `google-ime-only` で、`[tools] windowsGoogleImeOnly` が on (all で on) のマシンだけ ([後述](#microsoft-ime-を外す)) |
| `utf8-locale/Set-Utf8Locale.ps1` | `%USERPROFILE%\.config\powershell\Set-Utf8Locale.ps1` | 既定の文字コード (システム ロケールの ACP・OEMCP・MACCP) を UTF-8 (65001) にする (HKLM。UAC の確認が 1 回出る。効くのは再起動の後)。PowerShell の `Set-Utf8Locale` から呼ぶ。揃えるのは runner の `utf8-locale` で、`[tools] windowsUtf8Locale` が on (all で on) のマシンだけ ([後述](#utf-8-の既定の文字コード)) |
| `onedrive/Remove-OneDrive.ps1` | `%USERPROFILE%\.config\powershell\Remove-OneDrive.ps1` | このユーザーに入った OneDrive を外す (winget uninstall。アカウントをリンクしている・フォルダーをバックアップしている・PC 全体に入っているときは外さずに知らせる)。PowerShell の `Remove-OneDrive` から呼ぶ。外すのは runner の `onedrive-removal` で、`[tools] windowsOneDriveRemoval` が on (グループ `all` のみ既定 on、`almost`・`minimum` では off) のマシンだけ ([後述](#onedrive-を外す)) |
| `wsl/Install-Wsl.ps1` | `%USERPROFILE%\.config\powershell\Install-Wsl.ps1` | WSL と distro (runner はホストの値の `[wsl]`。既定は `Ubuntu-24.04` を `u24` の名前で) が入っていなければ入れる (WSL の機能は UAC の確認が出て、効くのは再起動の後。distro は `--no-launch` で入れ、初めてのユーザーは手で作る)。PowerShell の `Install-Wsl` から呼ぶ。入れるのは runner の `wsl` で、`[tools] windowsWsl` が on (all で on) のマシンだけ ([後述](#wsl)) |
| `privacy/Set-Privacy.ps1` | `%USERPROFILE%\.config\powershell\Set-Privacy.ps1` | プライバシーの設定 (新しい PC のセットアップの「デバイスのプライバシー設定の選択」で選ぶものと、オンライン音声認識) を共有しない側に揃える (このユーザーの値は HKCU。PC 全体の値は HKLM で、UAC の確認が 1 回出る。組織の管理で決まっている値は書かない)。PowerShell の `Set-Privacy` から呼ぶ。揃えるのは runner の `privacy-user`・`privacy-machine` で、`[tools] windowsPrivacy` が on (all で on) のマシンだけ ([後述](#プライバシーの設定)) |
| `alt-tab/Set-AltTab.ps1` | `%USERPROFILE%\.config\powershell\Set-AltTab.ps1` | Alt+Tab に Microsoft Edge のタブを表示しない設定 (`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` の `MultiTaskingAltTabFilter` = `3`) に揃える (管理者の権限は要らない。組織の管理で決まっている値は書かない)。PowerShell の `Set-AltTab` から呼ぶ。揃えるのは runner の `alt-tab` (いつも。minimum でも) ([後述](#alttab-のタブ表示)) |
| `openssh/github-known-hosts` | (配らない。runner の `ssh-known-hosts` の手順が読む) | GitHub が公開している SSH のホスト鍵 (ed25519・ecdsa・rsa。ホストの欄は `github.com`・`ssh.github.com`・`[ssh.github.com]:443`)。runner が `%USERPROFILE%\.ssh\known_hosts` に、足りない行だけを足す ([後述](#githubcom-の-known_hosts)) |
| `international/managed.json` | ユーザーのレジストリ `HKCU\Control Panel\International` の一部の値 | Windows の日付と時刻の形式のうち、dotfiles が持つ値だけ (短い日付・長い時刻・短い時刻)。manifest では配らず、runner の `international` が SetLocaleInfoW で書く ([後述](#日付と時刻の形式)) |
| `type-clipboard/Install-TypeClipboard.ps1` | `%USERPROFILE%\.config\powershell\Install-TypeClipboard.ps1` | 自作の type-clipboard を、GitHub の Release から固定した版 (SHA-256 も固定) で入れる。PowerShell の `Install-TypeClipboard` から呼ぶ。入れるのは runner の `type-clipboard` で、ホストの値の `[tools] windowsTypeClipboard` が on のマシンだけ ([後述](#type-clipboard)) |
| `cua-driver/Install-CuaDriver.ps1` | `%USERPROFILE%\.config\powershell\Install-CuaDriver.ps1` | Cua Driver (`trycua/cua` の `cua-driver-rs-v<版>`) を GitHub の Release の binary zip から固定した版 (SHA-256 も固定) で `%LOCALAPPDATA%\Programs\cua-driver` に展開し、ユーザー PATH に足す (UAC・常駐タスク・AGPL 拡張なし)。PowerShell の `Install-CuaDriver` から呼ぶ。入れて揃えるのは runner の `cua-driver` で、ホストの値の `[tools] windowsCuaDriver` が on (グループ `all` の既定。`almost`・`minimum` では off) のマシンだけ ([後述](#cua-driver)) |
| `opentofu/Install-OpenTofu.ps1` | `%USERPROFILE%\.config\powershell\Install-OpenTofu.ps1` | OpenTofu (`opentofu/opentofu` の `v<版>`) を GitHub Release の zip から固定した版 (SHA-256 も固定、公開 7 日猶予遵守) で `%LOCALAPPDATA%\Programs\opentofu` に展開し、ユーザー PATH に足す (UAC なし)。PowerShell の `Install-OpenTofu` から呼ぶ。ホスト別 `main.tf` を配置したマシンで runner の `opentofu` が揃える ([後述](#opentofu)) |
| `tofu/` | (配らない。runner の `tofu-provider` / `tofu` と `dotfiles tofu init` が読む) | Windows dotfiles の OpenTofu + 自前 Go Provider ハイブリッド層 (`provider/` の `terraform-provider-windotfiles`、`modules/base/` の共通モジュール、`templates/minimum/main.tf.tmpl` の雛形、`e2e/` の自動 E2E テストスイート。[後述](#opentofu)) |
| `op-reason/Install-OpReason.ps1` | `%USERPROFILE%\.config\powershell\Install-OpReason.ps1` | Windows の op-reason (自作の OSS。1Password CLI の wrapper) を、GitHub の Release から固定した版 (SHA-256 も固定) で `%LOCALAPPDATA%\Programs\op-reason` に入れる (v0.11.0 から既定は Per-User MSI インストーラー `op-reason-windows.msi` で、ユーザーの `PATH` とスタートメニューも登録。既存 zip 環境からの自動移行と Smart App Control 向けの `-Method zip` フォールバックを持つ)。PowerShell の `Install-OpReason` から呼ぶ。入れて揃えるのは runner の `op-reason` で、ホストの値の `[tools] onePassword` が on のマシンだけ ([後述](#op-reason)) |
| `ask-reason/Install-AskReason.ps1` | `%USERPROFILE%\.config\powershell\Install-AskReason.ps1` | Windows の ask-reason (自作の OSS。エージェントが人に何かを求めるコマンドの前に理由の窓を出す) を、GitHub の Release から固定した版 (SHA-256 も固定) の per-user の MSI で `%LOCALAPPDATA%\Programs\ask-reason` に入れる (ユーザーの `PATH` とスタートメニューにも登録。UAC は出ない)。PowerShell の `Install-AskReason` から呼ぶ。入れて揃えるのは runner の `ask-reason` で、ホストの値の `[tools] windowsAskReason` が on のマシンだけ ([後述](#ask-reason)) |
| (`nix/files/ask-reason/rules.json`) | `%LOCALAPPDATA%\ask-reason\rules.json` | ask-reason の追加の規則 (Playwright Extension 接続許可の 2 段階承認 `playwright-cli-attach` など)。Linux (WSL) の home-manager も同じファイルを `~/.config/ask-reason/rules.json` に置くので `nix/` に置き、manifest の `base = "nix"` で配る ([後述](#ask-reason)) |
| `link-picker/Install-LinkPicker.ps1` | `%USERPROFILE%\.config\powershell\Install-LinkPicker.ps1` | Windows の link-picker (自作の OSS。リンクを押すたびに、開くブラウザの profile と仮想デスクトップを選ぶ窓を出す) を、GitHub の Release から固定した版 (SHA-256 も固定) の per-user の MSI で `%LOCALAPPDATA%\Programs\link-picker` に入れる (UAC は出ない。Windows Installer を使えない PC は zip の `link-picker.exe install`)。既定のブラウザは替えず、既定でなければ知らせる。PowerShell の `Install-LinkPicker` から呼ぶ。入れて揃えるのは runner の `link-picker` で、ホストの値の `[tools] windowsLinkPicker` が on (既定は設定グループで決まる) のマシンだけ ([後述](#link-picker)) |
| `pjpd/Install-Pjpd.ps1` | `%USERPROFILE%\.config\powershell\Install-Pjpd.ps1` | Windows の pJPD (自作の OSS。回路基板風の直交自動配線を備えた構成図エディタのデスクトップアプリ) を、GitHub の Release から固定した版 (MSI・zip・展開中身 Tree の SHA-256 を固定) の per-user の MSI (SAC 等向けは `-Method zip`) で `%LOCALAPPDATA%\Programs\pJPD` に入れ、拡張子関連付け (既定で `--json-dispatcher` も) を揃える (UAC は出ない)。PowerShell の `Install-Pjpd` から呼ぶ。入れて揃えるのは runner の `pjpd` で、ホストの値の `[tools] windowsPjpd` が on (グループ `almost`・`all` で既定 on、`minimum` では off) のマシンだけ ([後述](#pjpd)) |
| `ntn/Install-Ntn.ps1` | `%USERPROFILE%\.config\powershell\Install-Ntn.ps1` | Notion の CLI の ntn を winget の `Notion.ntn` で固定した版に揃える。PowerShell の `Install-Ntn` から呼ぶ。入れて揃えるのは runner の `ntn` で、ホストの値の `[tools] windowsNtn` が on (既定は設定グループで決まる) のマシン ([後述](#ntn)) |
| `claude-code/Install-ClaudeCode.ps1` | `%USERPROFILE%\.config\powershell\Install-ClaudeCode.ps1` | Claude Code を GitHub の release の zip から固定した版 (隣の `claude-code-releases.json`) で `%LOCALAPPDATA%\Programs\claude-code` に入れて揃え、その置き場所をユーザーの PATH に足す (前に winget で入れたものがあれば外す。UAC を出さない)。PowerShell の `Install-ClaudeCode` から呼ぶ。入れて揃えるのは runner の `claude-code` で、ホストの値の `[tools] windowsClaudeCode` が on (既定は設定グループで決まる) のマシン ([後述](#claude-code)) |
| (`nix/pkgs/claude-code/releases.json`) | `%USERPROFILE%\.config\powershell\claude-code-releases.json` | Claude Code の固定した版と target ごとの sha256。`Install-ClaudeCode.ps1` が読む。Linux と macOS の home-manager も同じファイルを読むので `nix/` に置き、manifest の `base = "nix"` で配る ([後述](#claude-code-の新しい版が出たとき)) |
| `ghq/Install-Ghq.ps1` | `%USERPROFILE%\.config\powershell\Install-Ghq.ps1` | ghq を winget の `x-motemen.ghq` で固定した版に揃える。PowerShell の `Install-Ghq` から呼ぶ。入れて揃えるのは runner の `ghq` (いつも)。`cdrepo` が使う ([後述](#ghqfzf)) |
| `fzf/Install-Fzf.ps1` | `%USERPROFILE%\.config\powershell\Install-Fzf.ps1` | fzf を winget の `junegunn.fzf` の portable で固定した版に揃える (MSI の fzf が入っていれば、何も入れずに外し方を出す)。PowerShell の `Install-Fzf` から呼ぶ。入れて揃えるのは runner の `fzf` (いつも)。`cdrepo` が使う ([後述](#ghqfzf)) |
| `starship/Install-Starship.ps1` | `%USERPROFILE%\.config\powershell\Install-Starship.ps1` | starship (プロンプト) を winget の `Starship.Starship` の portable で、Linux と同じ固定した版に揃える (MSI の starship が入っていれば、何も入れずに外し方を出す)。PowerShell の `Install-Starship` から呼ぶ。入れて揃えるのは runner の `starship` (いつも)。`$PROFILE` の init の 1 行は runner の `starship-init` が足す ([後述](#starship)) |
| `mise/Install-Mise.ps1` | `%USERPROFILE%\.config\powershell\Install-Mise.ps1` | mise (言語のランタイムと道具の版を `mise.toml` で決めて入れる CLI) を winget の `jdx.mise` の portable で固定した版に揃える (manifest の依存の VCRedist は入れない)。PowerShell の `Install-Mise` から呼ぶ。入れて揃えるのは runner の `mise` (いつも)。shims の置き場をユーザーの PATH の頭に置くのは runner の `mise-shims-path` ([後述](#mise)) |
| `mise/dotfiles-settings.toml` | `%USERPROFILE%\.config\mise\conf.d\dotfiles-settings.toml` | mise の設定のうち dotfiles が決める既定 (`minimum_release_age` などは Linux の mise と同じ値。mise は `config.toml` より弱い設定として読む) ([後述](#mise-の設定)) |
| `mise/dotfiles-tools.toml` | `%USERPROFILE%\.config\mise\conf.d\dotfiles-tools.toml` | mise で全体に入れる道具 (bottom・go・jq・node) と固定した版の `[tools]` (mise は `config.toml` より弱いグローバルの設定として読む)。入れるのは runner の `mise-tools` (いつも) ([後述](#mise-で入れる道具)) |
| `openssh/Install-Sshd.ps1` | `%USERPROFILE%\.config\powershell\Install-Sshd.ps1` | dotfiles が winget で固定した OpenSSH の MSI に sshd (Server の機能) を足し、Tailscale (tailnet) と localhost からだけ、鍵でだけ SSH で入れる形 (sshd_config・Windows Firewall の拒否の規則・`administrators_authorized_keys`・自動の起動) に揃える。PowerShell の `Install-Sshd` から呼ぶ。入れるのは runner の `sshd` で、ホストの値の `[tools] windowsSshd` が on (minimum では既定で off) のマシンだけ ([後述](#sshd)) |
| `tailscale/Install-Tailscale.ps1` | `%USERPROFILE%\.config\powershell\Install-Tailscale.ps1` | Tailscale を winget の `Tailscale.Tailscale` (machine スコープの MSI) で、固定した版で入れる (入っていないときだけ。入れた後は Tailscale の自動更新に任せる)。PowerShell の `Install-Tailscale` から呼ぶ。入れるのは runner の `tailscale` で、ホストの値の `[tools] windowsTailscale` が on (minimum では既定で off) のマシンだけ ([後述](#tailscale)) |
| `tailscale/Set-TailscaleUnattended.ps1` | `%USERPROFILE%\.config\powershell\Set-TailscaleUnattended.ps1` | Tailscale を無人運転 (Run unattended) にするシステムポリシー (`HKLM\SOFTWARE\Policies\Tailscale` の `UnattendedMode` = `always`) を書く・dotfiles が書いた値を外す (UAC の確認が 1 回出る)。PowerShell の `Set-TailscaleUnattended` から呼ぶ。書くのは runner の `tailscale-unattended` で、`[tools] windowsTailscale` が on のマシンは既定で書く (`[tailscale] unattended` の既定は true。外したいホストだけ `unattended = false` と明示する。[後述](#tailscale-の無人運転)) |
| `t3-code/Install-T3Code.ps1` | `%USERPROFILE%\.config\powershell\Install-T3Code.ps1` | T3 Code を winget の `T3Tools.T3Code` (user スコープ) で、固定した版で入れる (入っていないときだけ。入れた後は T3 Code の自動更新に任せる)。PowerShell の `Install-T3Code` から呼ぶ。入れるのは runner の `t3-code` で、ホストの値の `[tools] windowsT3Code = true` (minimum では既定で false) のマシンだけ ([後述](#t3-code)) |
| `thorium/Install-Thorium.ps1` | `%USERPROFILE%\.config\powershell\Install-Thorium.ps1` | Thorium Reader を winget の `EDRLab.Thorium` (user スコープ) で、固定した版で入れる (入っていないときだけ。UAC は出ない。入っている版の方が新しくても下げない)。PowerShell の `Install-Thorium` から呼ぶ。入れるのは runner の `thorium` で、ホストの値の `[tools] windowsThorium = true` (minimum では既定で false) のマシンだけ ([後述](#thorium-reader)) |
| `glab/Install-Glab.ps1` | `%USERPROFILE%\.config\powershell\Install-Glab.ps1` | GitLab CLI (`glab`) を winget の `GLab.GLab` (user スコープの Inno Setup) で固定した版に揃える (UAC は出ない。machine スコープが入っていれば手を出さず外し方を出す)。PowerShell の `Install-Glab` から呼ぶ。入れて揃えるのは runner の `glab` で、ホストの値の `[tools] windowsGlab` が on (既定は almost・all で on、minimum で off) のマシンだけ ([後述](#gitlab-cli-glab)) |
| `aws-cli/Install-AwsCli.ps1` | `%USERPROFILE%\.config\powershell\Install-AwsCli.ps1` | AWS CLI (`aws`) を winget の `Amazon.AWSCLI` (user スコープの WiX MSI) で固定した版に揃える (UAC は出ない。machine スコープが入っていれば手を出さず外し方を出す)。PowerShell の `Install-AwsCli` から呼ぶ。入れて揃えるのは runner の `aws-cli` で、ホストの値の `[tools] windowsAwsCli` が on (既定は almost・all で on、minimum で off) のマシンだけ ([後述](#aws-cli)) |
| `gcloud/Install-Gcloud.ps1` | `%USERPROFILE%\.config\powershell\Install-Gcloud.ps1` | Google Cloud CLI (`gcloud`) を GCS の bundled-python 同梱版 zip から固定した版 (SHA-256 固定) で `%LOCALAPPDATA%\Programs\google-cloud-sdk` に展開して揃え、その `bin` をユーザーの PATH に足す (UAC は出ない)。PowerShell の `Install-Gcloud` から呼ぶ。入れて揃えるのは runner の `gcloud` で、ホストの値の `[tools] windowsGcloud` が on (既定は almost・all で on、minimum で off) のマシンだけ ([後述](#google-cloud-cli-gcloud)) |
| `mupdf/Install-MuPDF.ps1` | `%USERPROFILE%\.config\powershell\Install-MuPDF.ps1` | MuPDF (`mutool`) を公式 Windows 配布 zip から固定した版 (SHA-256 固定) で `%LOCALAPPDATA%\Programs\mupdf` に展開して揃え、そのディレクトリをユーザーの PATH に足す (UAC・常駐プロセスなし)。PowerShell の `Install-MuPDF` から呼ぶ。入れて揃えるのは runner の `mupdf` で、ホストの値の `[tools] windowsMupdf` が on (既定は almost・all で on、minimum で off) のマシンだけ ([後述](#mupdf-mutool)) |
| `chrome/Install-Chrome.ps1` | `%USERPROFILE%\.config\powershell\Install-Chrome.ps1` | Google Chrome を winget の `Google.Chrome` (machine スコープの MSI) で、入っていなければ入れる (版は固定しない。Chrome が自分で上げる。入れるときだけ UAC の確認が出る)。PowerShell の `Install-Chrome` から呼ぶ。入れるのは runner の `chrome` (ホストの値の `[tools]` の `windowsChrome`。all で on、minimum では off。[後述](#google-chrome)) |
| `1password/Install-1Password.ps1` | `%USERPROFILE%\.config\powershell\Install-1Password.ps1` | 1Password のデスクトップアプリを winget の `AgileBits.1Password` の MSIX で、入っていなければ入れる (版は固定しない。1Password が自分で上げる。UAC は出ない)。PowerShell の `Install-1Password` から呼ぶ。入れるのは runner の `1password` (ホストの値の `[tools]` の `windowsOnePassword`。all で on。[後述](#1password)) |
| `claude-desktop/Install-ClaudeDesktop.ps1` | `%USERPROFILE%\.config\powershell\Install-ClaudeDesktop.ps1` | Claude Desktop (Claude のデスクトップ版) を winget の `Anthropic.Claude` の MSIX (`--installer-type msix`) で、固定した版で入れる (入っていないときだけ。管理者の権限で入れるので UAC の確認が 1 回出る。入れた後は Claude Desktop の自動更新に任せる)。PowerShell の `Install-ClaudeDesktop` から呼ぶ。入れるのは runner の `claude-desktop` で、ホストの値の `[tools] windowsClaudeDesktop` が on (グループ `all` のみ既定 on、`almost`・`minimum` では off) のマシンだけ ([後述](#claude-desktop)) |
| `winget-app/Install-WingetApp.ps1` | `%USERPROFILE%\.config\powershell\Install-WingetApp.ps1` | 版を固定しない winget のアプリ (`-Id` に winget の ID を渡す) が入っていなければ入れる (`winget list` か、`-Command` を渡せば PATH のそのコマンドで見る。machine スコープのものは UAC の確認が出る)。winget の source に無いアプリは `-Source msstore` で Microsoft Store の source を見る (LINE)。`-Shortcut` を渡せば、このユーザーのスタートメニューにショートカットも置く (portable の GUI アプリ向け)。PowerShell の `Install-WingetApp` から呼ぶ。入れるのは runner の手順 `everything`・`7zip`・`notion-app`・`discord`・`obs-studio`・`slack`・`firefox`・`google-drive`・`gemini-desktop`・`screentogif`・`voicemeeter`・`rufus`・`treesize`・`line`・`op-cli` で、ホストの値の `[tools]` のアプリごとの switch (`almost`・`all` で on。1Password CLI は `onePassword`) が on のマシンだけ ([後述](#winget-のアプリ)) |
| `winget/Install-WinGet.ps1` | `%USERPROFILE%\.config\powershell\Install-WinGet.ps1` | winget 自身 (アプリ インストーラー) を、GitHub の `microsoft/winget-cli` の Release から固定した版 (msixbundle と依存の zip の SHA-256 も固定) で、固定した版より古ければ上げる (下げない。UAC を出さない)。PowerShell の `Install-WinGet` から呼ぶ。入れて揃えるのは runner の `winget` (いつも。winget を使うほかの手順より先に流す) ([後述](#winget)) |
| `codex/Install-Codex.ps1` | `%USERPROFILE%\.config\powershell\Install-Codex.ps1` | OpenAI の Codex CLI を GitHub の release の package から固定した版 (隣の `codex-releases.json`) で `%LOCALAPPDATA%\Programs\codex` に入れて揃え、その `bin` をユーザーの PATH に足す (前に winget で入れたものがあれば外す。UAC を出さない)。PowerShell の `Install-Codex` から呼ぶ。入れて揃えるのは runner の `codex` で、ホストの値の `[tools] windowsCodex` が on (既定はグループ all だけ) のマシンだけ ([後述](#codex-cli)) |
| (`nix/pkgs/codex/releases.json`) | `%USERPROFILE%\.config\powershell\codex-releases.json` | Codex CLI の固定した版と target ごとの sha256。`Install-Codex.ps1` が読む。Linux と macOS の home-manager も同じファイルを読むので `nix/` に置き、manifest の `base = "nix"` で配る ([後述](#codex-cli-の新しい版が出たとき)) |
| `agy/Install-Agy.ps1` | `%USERPROFILE%\.config\powershell\Install-Agy.ps1` | Google の Antigravity CLI (`agy`) を winget の `Google.AntigravityCLI` で、固定した版で入れる (入っていないときだけ。入れた後は agy の自己更新に任せ、固定版より新しい版が入っていれば下げずに揃っている扱い)。PowerShell の `Install-Agy` から呼ぶ。入れるのは runner の `agy` で、ホストの値の `[tools] windowsAgy = true` (minimum では既定で false) のマシンだけ ([後述](#antigravity-agy)) |
| `agy/AGENTS.windows.md` | (配らない。runner の `agy-files` の手順が、`nix/files/agents/INSTRUCTIONS.md` と合わせて `%USERPROFILE%\.gemini\AGENTS.md` を作る) | Windows の Antigravity (`agy`) の `AGENTS.md` の冒頭 ([後述](#antigravity-agy)) |
| `codex/AGENTS.windows.md` | (配らない。runner の `codex-files` の手順が、`nix/files/agents/INSTRUCTIONS.md` と合わせて `%USERPROFILE%\.codex\AGENTS.md` を作る) | Windows の Codex CLI の `AGENTS.md` の冒頭 ([後述](#codex-cli)) |
| `claude-code/CLAUDE.windows.md` | (配らない。runner の `claude-files` の手順が、`nix/files/agents/INSTRUCTIONS.md` と合わせて `%USERPROFILE%\.claude\CLAUDE.md` を作る) | Windows の Claude Code の CLAUDE.md の冒頭 (runner が配ること・直し方) ([後述](#claude-code-の設定)) |
| `claude-code/skip-skills.txt` | (配らない。runner の `claude-files` の手順が読む) | Windows の Claude Code に張らない dotfiles の skill (Nix・そのマシンの `~/dotfiles` を前提にするもの) ([後述](#claude-code-の設定)) |
| `claude-code/t3/settings.json` | `%USERPROFILE%\.claude\t3\settings.json` (manifest では配らず、runner の `claude-t3` の手順が置く) | T3 Code の会話だけの Claude の設定。T3 の Launch arguments の `--settings` が読む (herdr と hc のハブ・子の skill を off・`pjp-t3-hub` を on にする `skillOverrides`) ([後述](#claude-code-の設定)) |
| `claude-code/t3/CLAUDE.t3.md` | `%USERPROFILE%\.claude\t3\CLAUDE.t3.md` (`claude-t3` の手順が置く) | T3 Code の会話だけの指示。T3 の Launch arguments の `--append-system-prompt-file` が system prompt の後ろに足す (herdr-app を前提にした指示の読み替え) ([後述](#claude-code-の設定)) |
| (`nix/home/modules/git.toml`) | `%USERPROFILE%\.config\git\config`・`ignore`・`config.<owner>` | git の設定のうち、どの OS でも同じにする値 (名前とメール・pollenjp-sub の名前とメール・alias・core など・ignore) の正本。WSL の home-manager (`nix/home/modules/git.nix`) と runner の `git-config` の手順が同じファイルを読む ([後述](#git-の設定)) |

## bootstrap (新しい Windows で最初に流す)

新しい Windows で最初に流す PowerShell の script (`bootstrap/Install-Bootstrap.ps1`)。Rust の runner を動かせるところまで (Git for Windows・
PowerShell 7 と dotfiles・agent-skills の clone。runner の exe は `dotfiles` 関数が GitHub の Release から落とす。[runner の exe (Release)](#runner-の-exe-release))
を揃える。WSL は要らない。Windows の環境を Windows 側の runner で作る最初の段で、
その後は runner (`runner/`。[後述](#runner-windows-の側で確かめて揃える)) が揃える。経緯は
[ADR 058](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/058_win_runner_bootstrap_20261115T225331JST/README.md)
(ADR 010 の前提「WSL のある Windows だけ」を改めた) と、gh にログインできない PC でも流せる形にした dotfiles-private の ADR 111
(`docs/adr/111_win_runner_without_gh_*`)、runner を build 済みの exe で配り、既定の形から Build Tools と rustup を外した dotfiles-private の
ADR 117 (`docs/adr/117_win_runner_exe_release_*`)。

形は 4 つ (`-Gh` と `-Rust` は組み合わせられる)。どの Windows でも流せる:

| 形 | 使う PC | gh | Build Tools と rustup | clone | ホストの値 |
| --- | --- | --- | --- | --- | --- |
| 既定 (引数なし) | gh にログインできない PC (客先の PC など。pollenjp の private な repo を取れない) と、gh も private な repo も使わない PC | 入れない・ログインしない | 入れない・確かめない (runner は配った exe で動く) | public な dotfiles と agent-skills (公開の skill 置き場。[後述](#公開の-skill-置き場-agent-skills)) だけを、資格情報なしの HTTPS で (origin は `https://github.com/pollenjp/<名前>.git`) | 雛形 `templates/host.minimum.toml` を `%USERPROFILE%\.config\dotfiles\host.toml` に写す (あれば上書きしない。dotfiles-private の clone がある PC でも写さない) |
| `-Gh` | 社用の GitHub アカウントだけを使う PC など、gh の導入・ログインだけを使いたい PC (ホストの値の `windowsGh = true`、`pjpPrivateRepos = false`。[ホストの値](#ホストの値)) | 入れて、その PC で使うアカウントで github.com にログインする | 既定と同じ (`-Gh -Rust` で併用可) | 既定と同じ (public な dotfiles と agent-skills だけ) | 既定と同じ (`templates/host.minimum.toml` を写す) |
| `-Rust` | 既定の形の PC のうち、runner を手元で build する (win/runner を直して試す)・agent-selector (`nix/pkgs/agent-selector`) やハブと子の道具 (`nix/pkgs/pjp-tools`) を手元で直して試す PC | 既定と同じ (`-Gh -Rust` で併用可) | 入れる | 既定と同じ | 既定と同じ |
| `-Private` | pollenjp の private な repo (dotfiles-private・agent-skills-private) を使う PC (ホストの値の `pjpPrivateRepos` と `windowsGh` が on のもの。[ホストの値](#ホストの値)) | 入れて、pollenjp のアカウントで github.com にログインする (`-Gh` を含む) | 入れる (`-Rust` を含む。agent-skills-private の道具を cargo で作るため) | dotfiles・dotfiles-private・agent-skills-private を gh の資格情報で (origin は WSL と同じ ssh の URL)。public な agent-skills は既定の形と同じ | dotfiles-private の `win/hosts/` から引く (雛形は写さない) |

- bootstrap はホストの値を読まない (clone する前に流すので)。どの形で流すかは、人がこの表で決める。runner の手順 `bootstrap` (`-Check` で確かめる
  だけ) はいつも on で、`pjpPrivateRepos` が on のホストでは `-Check -Private`、`pjpPrivateRepos` が off で `windowsGh` のみ on のホストでは
  `-Check -Gh`、両方 off のホストでは `-Check` を流す (`-Rust` は付けないので、`-Rust` で揃えた PC でも Build Tools と rustup の行は出ない。
  [runner の手順](#runner-の手順))
- 既定の形で揃えた PC で、後から gh だけを使いたくなったら `-Gh` で、runner を手元で build したくなったら `-Rust` で流し直す (`-Gh -Rust` で両方も可)
- 既定の形や `-Gh` で流した PC で後から pollenjp の private な repo を使うなら、`-Private` で流し直す (gh を入れてログインし、無い clone を足す)。手元の `host.toml` が
  残っていて dotfiles-private にもホストの値を書くと、runner の apply は止まる (どちらを使うか決まらない。手元の方を退ける)。既定の形で始めて
  後から private な repo を足す流れの例は、[例: minimum から始めて、後から private な repo を足す](#例-minimum-から始めて後から-private-な-repo-を足す)
- 普通の (管理者でない) PowerShell で流す。管理者の PowerShell だと何も変えずに止まる (clone と rustup が管理者の持ち物になり、普通の
  権限の git が `dubious ownership` で止まるため)。UAC は道具ごとに出る (普段のアカウントが管理者の PC の PowerShell 7 (MSIX) と rustup は
  ユーザー単位に入るので出ない。管理者でない PC の PowerShell 7 は MSI なので出る)。入れたての Windows 11 で Git だけは、昇格した winget で
  入れ直すことがある (下の「bootstrap がすること」の表)
- 対象の CPU は x64 だけ (ARM64 の Windows は今は対象外)

### bootstrap を流す

新しい Windows (git が無い) では、Windows PowerShell でファイルに落としてから流す (`irm … | iex` にしない。読んでから流せるように):

```powershell
$f = Join-Path $env:TEMP 'Install-Bootstrap.ps1'
Invoke-WebRequest -UseBasicParsing -OutFile $f https://raw.githubusercontent.com/pollenjp/dotfiles/main/win/bootstrap/Install-Bootstrap.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File $f -Check            # 何も変えずに状態を出す
powershell -NoProfile -ExecutionPolicy Bypass -File $f                   # 揃える (既定の形。gh も Build Tools も使わない)
powershell -NoProfile -ExecutionPolicy Bypass -File $f -Gh               # gh の導入とログインも行う PC (社用アカウント等。private repo は clone しない)
powershell -NoProfile -ExecutionPolicy Bypass -File $f -Rust             # runner を手元で build する PC (Build Tools と rustup も入れる。-Gh と併用可)
powershell -NoProfile -ExecutionPolicy Bypass -File $f -Private          # pollenjp の private な repo も使う PC (-Gh と -Rust を含む)
```

clone した後は、clone の中のものを流す (冪等。揃っていれば何もしない。`-Gh` や `-Private` で揃えた PC は同じ switch を付ける):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File $HOME\ghq\github.com\pollenjp\dotfiles\win\bootstrap\Install-Bootstrap.ps1 -Check
```

### bootstrap の後に打つ

揃え終えると (終了コード 0)、bootstrap が次に打つコマンドを出す。PowerShell 7 の新しい窓 (スタートメニューの PowerShell 7 か、Windows Terminal の
PowerShell。bootstrap を流した窓は PATH が古い) で、clone の `dotfiles.ps1` を読み込んで runner を流す:

```powershell
. "$HOME\ghq\github.com\pollenjp\dotfiles\win\powershell\dotfiles.ps1"
dotfiles apply
```

- **前に bootstrap を流した PC は、先に clone を進める。** bootstrap は既にある clone を進めないので、前に流したときの古い clone が残る。launcher の無い
  古い clone の `dotfiles` 関数は直せず (古いまま動き、runner を cargo run で build する)、Build Tools の無い PC では落ちる。bootstrap は古い clone を
  見つけると次に打つコマンドの頭に進める 1 行を出すので、それを先に打つ。手で進めるなら、`dotfiles.ps1` を読み込む前に:

  ```powershell
  git -C "$HOME\ghq\github.com\pollenjp\dotfiles" pull --ff-only
  ```

  (`-Private` で揃えた PC は origin が ssh の URL なので、`& "$HOME\ghq\github.com\pollenjp\dotfiles\win\powershell\Invoke-DotfilesSelfUpdate.ps1"`
  で gh の資格情報で進める。[clone を進める](#clone-を進める-dotfiles---self-update))。進めた後は PowerShell 7 の新しい窓で読み込み直す
- 初めての `dotfiles apply` は、clone に合う runner の exe を GitHub の Release から落とす (github.com と release-assets.githubusercontent.com に
  届くこと。[runner の exe (Release)](#runner-の-exe-release))。プロキシの内側の PC は、Windows のプロキシの設定 (PowerShell の `Invoke-WebRequest` が
  使う) を先に入れる
- `dotfiles apply` の手順 `powershell-profile` が `$PROFILE` に `dotfiles.ps1` を読む 1 行を足すので、2 回目からは新しい PowerShell で `dotfiles` を
  打てる。先に見るなら `dotfiles check` か `dotfiles apply --dry-run`
- ホストの値は、既定の形なら手元の `host.toml` (minimum の雛形)、`-Private` なら dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml`。無ければ
  `dotfiles check` が ⚠ を出し、`apply` は止まる ([ホストの値](#ホストの値))
- runner は PowerShell 7 に `$PROFILE` の場所を聞き、手順 `international` も PowerShell 7 で流す。Windows PowerShell 5.1 だけの PC では
  2 つが手作業 (manual) で残り、`dotfiles.ps1` も読まれないので、bootstrap が PowerShell 7 を入れる

| 終了コード | 意味 |
| --- | --- |
| 0 | 直すことが無い (古い clone の ⚠ は知らせるだけで、0 のまま) |
| 3 | 入っていない・無いものだけ (引数なしで流せば揃う。締めの行は「入っていない・無いものがある → 引数なしで流すと揃える」) |
| 1 | ほかに直すことがある (表の ⚠ の行を見る)。足りない・ずれているもの (pin・Build Tools の部品・rustup の設定と既定の host・gh のログイン) は引数なしで流せば直り (締めの行は「足りないもの・ずれているものがある → 引数なしで流すと直す」)、固定した版より古い Git for Windows・GitHub CLI は `-Upgrade` で上がり (締めの行は「固定した版より古いものがある → -Upgrade で上げる」。`dotfiles apply` が流す)、bootstrap では直らない差は ※ の手順で直す。Ctrl+C で止めた・揃えきれなかったときも |
| 2 | winget が無い (Microsoft Store の「アプリ インストーラー」を入れる)・思わぬ例外 |

- 道具を入れるときの UAC で「はい」を押さない・installer の窓を閉じると、その道具は入らず「インストーラーが取り消された」と出て、
  締めの表の ⚠ とともに終了コード 1 で終わる。流し直すと、もう一度入れる

### 例: minimum から始めて、後から private な repo を足す

pollenjp の private な repo を使う PC を、初めから `-Private` で揃える代わりに、既定の形で始め、ブラウザと 1Password と AI (Claude Code・Codex CLI・
Antigravity CLI のどれか) を揃えてから private な repo を足す流れ。gh のログインを、ブラウザと 1Password が使えるようになった後に回せる。
上の「既定の形や `-Gh` で流した PC で後から pollenjp の private な repo を使うなら、`-Private` で流し直す」の 1 例で、新しい PC の手順の細部
(OOBE・画面でだけ変えられる設定・WSL の中) は dotfiles-private の `docs/runbooks/new-pc-windows.md`。

1. 既定の形 (引数なし) で bootstrap を流す ([bootstrap を流す](#bootstrap-を流す))。手元の `%USERPROFILE%\.config\dotfiles\host.toml` に minimum の
   雛形ができる
2. 手元の `host.toml` の `[tools]` に、Google Chrome と 1Password と使う AI の switch だけを足して `dotfiles apply` を流す。どれも gh 無しで入る
   (winget と、public な repo の Release から落とす):

   ```toml
   [tools]
   windowsChrome = true        # Google Chrome (minimum に入らない。machine スコープの MSI で、入れるときに UAC の確認が 1 回出る)
   windowsOnePassword = true   # 1Password のデスクトップアプリ (MSIX。UAC は出ない)
   onePassword = true          # 1Password CLI (op) と op-reason
   windowsAgy = true           # 使う AI (windowsClaudeCode・windowsCodex・windowsAgy のどれか。windowsAgy は windowsChrome が要る。Node.js は mise-tools で常時入る)
   ```

3. 人がログインする (1Password にサインイン → パスキーのアプリを 1Password にする → Chrome にサインイン → AI にログイン)
4. clone の bootstrap を `-Private` で流し直す (gh を入れてログインし、dotfiles-private と agent-skills-private を clone し、Build Tools と rustup を
   入れる)。gh のログインは、3. で揃えた Chrome と 1Password で通せる。続けて `host.toml` の `[tools]` に `windowsGh`・`pjpPrivateRepos`・
   `privateSkills` を `true` で足し、`dotfiles apply` を流す
5. AI に `host.toml` をその PC の設定 (`group = "all"` や道具の switch) にさせて apply し、Windows の AI に配る skill `pjp-dotfiles-register-win-host` で
   dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` (example-host なら `alice@example-host.toml`) へ移す (登録する)。下書きを人と確かめ、
   `dotfiles check --host-file <下書き>` で検査して PR を出す。ホストの要約 (dotfiles-private の `docs/hosts/`) は、その PR の CI が出し直す。merge の後に
   `dotfiles --self-update` で clone を進めてから、手元の `host.toml` を退ける (両方あると apply が止まる。[ホストの値](#ホストの値))
6. 以降は AI と一緒に、ホストの値を直して apply する

- gh・private な clone・Build Tools と rustup (4.) は bootstrap の分なので、runner の apply だけでは入らない (手順 `bootstrap` は `-Check -Private` で
  確かめて ⚠ を出すだけ)
- 登録 (5.) の細部は、[ホストの値](#ホストの値) の登録の行と skill `pjp-dotfiles-register-win-host` (Nix の要らない手順だけで書いてあり、Windows の
  Claude Code・agy・Codex で使える)
- gh にログインできない PC は 4. を飛ばし、5. は手元の `host.toml` だけを直す。`-Gh` の PC は 1. を `-Gh` で流し、2. で `windowsGh = true` を足す
  (`pjpPrivateRepos` は off のまま)

### bootstrap がすること

1. 最初に Smart App Control (SAC) を確かめる (`-Check` でも)。オフでなければ (オン・評価モード) 警告を出して続ける (止めない)。
   オンだと runner の exe (配った exe も、cargo が作った exe と build script も) は止められて動かないので、runner を流す前にオフにする
   (Windows セキュリティ → アプリとブラウザーの制御 → スマート アプリ コントロールの設定。Windows によっては戻すのに再インストールが要る)。
   SAC は、出どころによらず評判も署名も無い exe を止める (配った exe は署名していない)。組織の管理下の PC では SAC は無効になる。script は
   SAC を変えない
2. 道具を固定した版で入れ、winget の pin を足す (この順。rustup-init が MSVC を見るので、Build Tools を rustup より先に入れる。GitHub CLI は
   `-Gh`・`-Private` のときだけ、Build Tools と rustup は `-Rust`・`-Private` のときだけ。PowerShell 7 は入れ方を問わず認め、入っていないときだけ入れる。普段のアカウントが管理者でない PC は、MSIX しか無ければ
   MSI を足す。[PowerShell 7 (入れ方を問わず認める)](#powershell-7-入れ方を問わず認める)):

   | 道具 | winget の ID | 固定した版 (param) | 入れ方 |
   | --- | --- | --- | --- |
   | Git for Windows | `Git.Git` | `2.56.1.2` (`-GitVersion`) | machine の scope (`C:\Program Files\Git`)。インストーラーの選択肢は既定のまま。入れたての Windows 11 の winget (v1.11.510) は、昇格していないと machine の scope の source を開けず、`Failed to open the predefined source` (`0x80070005`) で落ちる。そのときだけ、同じ引数を昇格した winget で打ち直す (System32 の Windows PowerShell を UAC で昇格させて打つ。UAC の確認は Git の installer の代わりにそこで 1 回出る。普段のアカウントが管理者でない PC で、昇格した側のアカウントに winget が無ければ、そのアカウントと登録の手を出す) |
   | GitHub CLI (`-Gh`・`-Private` だけ) | `GitHub.cli` | `2.106.1` (`-GhVersion`) | MSI (`C:\Program Files\GitHub CLI`)。`--silent` を付けないので、UAC と進み具合の小さな窓が出る (per-machine の MSI は、quiet だと管理者でない PowerShell から UAC を出せずに落ちる) |
   | PowerShell 7 | `Microsoft.PowerShell` | `7.6.11.0` (`-PwshVersion`) | 入っていないときだけ入れる。普段のアカウントが管理者の PC は MSIX (`--installer-type msix`。ユーザー単位に入るので UAC は出ない。`--silent`)、管理者でない PC は MSI (`--installer-type wix --custom "USE_MU=0 ENABLE_MU=0"`。`C:\Program Files\PowerShell\7`。`--silent` を付けないので、UAC で管理者の資格情報を入れる。Microsoft Update の更新には入れない)。管理者でない PC で MSIX しか無ければ MSI を `--force` で足す (入っている MSIX があると、winget は install を upgrade に替えて止まるため)。入れた直後に、7.6 の線に留める pin (`--version 7.6.*`) を足す。7.6 (LTS) の MSIX は package `Microsoft.PowerShell-LTS` で、7.7 からの MSIX (別の package `Microsoft.PowerShell`) へは上がらない。7.7 からは MSI も無い |
   | Visual Studio Build Tools 2022 (`-Rust`・`-Private` だけ) | `Microsoft.VisualStudio.2022.BuildTools` | `17.14.45` (`-VsBuildToolsVersion`) | C++ のワークロード (`Workload.VCTools`。必須の部品だけ)・x64 の MSVC (`VC.Tools.x86.x64`)・Windows SDK (`Windows11SDK.26100`)・英語の言語パック。MSVC と SDK は rustup が自分で入れるときと同じ部品。`--silent` を付けないので、UAC と進み具合の窓が出る。数 GB を落とすので 10 分以上かかることがある |
   | rustup (`-Rust`・`-Private` だけ) | `Rustlang.Rustup` | `1.29.3` (`-RustupVersion`) | 既定の host を MSVC (`--default-host x86_64-pc-windows-msvc`) にし、toolchain は入れない (`--default-toolchain none`。版は runner の `rust-toolchain.toml` が決める)。自己更新を止める (`rustup set auto-self-update disable`) |

   Rust は MSVC の host (`x86_64-pc-windows-msvc`) を使う。GNU の host (`x86_64-pc-windows-gnu`) にしないのは、`windows-sys` 0.61 が使う
   `windows-link` の `raw-dylib` の build に MinGW の `dlltool` と `as` が要り、GNU の toolchain に同梱の `dlltool` だけでは import library を
   作れないため (`windows-latest` の GitHub Actions は MinGW が入っているので通る)。
   - 入っている Build Tools に足りないもの (ワークロード・MSVC・SDK) があれば、Visual Studio Installer で足す (UAC と進み具合の窓)。Windows SDK は
     10 か 11 のどれかがあれば足りたことにする
   - 入っている rustup の既定の host (`rustup show` の `Default host`) が MSVC でなければ (GNU にしていた Windows など)、
     `rustup set default-host x86_64-pc-windows-msvc` で直す。入っている toolchain には触らない (GNU の toolchain が残っていて要らなければ
     `rustup toolchain list` で見て `rustup toolchain uninstall <名前>` で外す)
3. (`-Gh`・`-Private` だけ) gh が github.com にログインしていなければ `gh auth login --hostname github.com --web --clipboard --git-protocol ssh --skip-ssh-key --scopes workflow` を流す
   (一回限りのコードは gh がクリップボードに入れるので、Enter で開いたブラウザーに貼り付けて認める)。`--git-protocol ssh` にするのは、gh に
   `~/.gitconfig` の credential helper を書かせないため。`--scopes workflow` は、`.github/workflows/` を変える commit を push できるように
   するため (前にログインしたマシンで足りなければ `gh auth refresh -h github.com -s workflow`)
   - コードを写そうとして Ctrl+C を押すと gh が止まる。そのときも bootstrap は止まらずに読み直しと締めの表まで出し、clone はせずに終了コード
     1 で終える (流し直すと、ログインからやり直す)。ログインのほかの所で Ctrl+C を押したときは、止めたことを 1 行出して終了コード 1 で終える
4. 無い repo を `%USERPROFILE%\ghq\github.com\pollenjp\` に clone する (ghq の既定の root。既定の形は dotfiles と agent-skills、`-Private` は
   dotfiles・dotfiles-private・claude-skills と agent-skills)
   - 既定の形は、github.com の credential helper を空にして (Git Credential Manager を呼ばない)、資格情報なしの HTTPS (`https://github.com/pollenjp/dotfiles.git`)
     で clone する。origin もその URL。プロキシの内側の PC は、git の `http.proxy` を自分で設定してから流す
   - `-Private` は、gh の資格情報で HTTPS を通す組 (`nix/pkgs/git-gh` と同じ) を、clone のときだけ `-c` で渡す。origin は WSL と同じ ssh の URL
     (`git@github.com:pollenjp/<repo>.git`) のまま。`~/.gitconfig` は書かない。public な agent-skills は、どの形でも既定の形と同じく資格情報なしの
     HTTPS で clone する (Linux の `nix/scripts/bootstrap-agent-skills.sh` と同じく、origin も HTTPS の URL)
   - `core.autocrlf=false` をその repo に書く。Git for Windows の既定 (`true`) のままだと LF が CRLF で取り出され、repo の中身と
     バイト列がずれる
   - あるディレクトリと clone には触らない (取得もしない)。git の repo でない・origin が別の repo・`core.autocrlf` が `true` なら ⚠ で
     知らせる (退けて流し直すと clone し直す)。origin は ssh と https のどちらの URL でもよい (既定の形で clone した後に `-Private` で流してもよい)
   - dotfiles の clone が古ければ ⚠ で知らせる (知らせるだけで、終了コードと締めの行には数えない)。古いのは、runner の launcher
     (`win\powershell\Invoke-DotfilesRunner.ps1`) が無い clone (その clone の `dotfiles` 関数は runner を cargo run で build して起こし、Build Tools の
     無い PC では `link.exe` が無くて落ちる) と、origin の既定の branch の先頭の commit を HEAD が含まない clone。先頭は `git ls-remote` で読むだけで、
     clone の ref も作業ツリーも変えない (dotfiles は public なので、どの形でも資格情報なしの HTTPS で読む。つながらなければ見ない)。揃ったときに出す
     次に打つコマンドの頭に、進める 1 行 (clone にある `Invoke-DotfilesSelfUpdate.ps1`。無ければ `git -C <clone> pull --ff-only`) を足す
     ([bootstrap の後に打つ](#bootstrap-の後に打つ))
5. (既定の形だけ) 手元のホストの値 `%USERPROFILE%\.config\dotfiles\host.toml` も dotfiles-private の clone も無ければ、clone の雛形
   `win/templates/host.minimum.toml` を写す (あれば上書きしない。dotfiles-private の clone がある PC は、ホストの値をそこから引くので写さない)
6. 揃え終えたら (終了コード 0。初めから揃っていたときも)、次に打つコマンドを出す ([bootstrap の後に打つ](#bootstrap-の後に打つ))。`-Check` では
   出さない (runner の手順 bootstrap が毎回 `-Check` を流すので)

- 引数なし (と `-Gh`・`-Rust`・`-Private`) では、入っている道具の版が固定した版と違っても揃えない。Git for Windows と GitHub CLI が固定した版より
  古ければ、`-Upgrade` で上げるものとして ⚠ と ※ を出す (runner の `dotfiles apply` の手順 `bootstrap` が `-Upgrade` を流す。下の
  「古い Git と gh を上げる (-Upgrade)」)。新しい版 (下げない) と、Build Tools・rustup の版のずれは、⚠ と手で揃える手順の ※ を出す (下の
  「版のずれを手で揃える」)
- 見るのは固定した版の置き場所だけ。別の形で入っているもの (user の scope の Git・zip の gh・Visual Studio の Community や 2026) があっても、
  固定した版を並べて入れる。どちらが使われるかは PATH の順や rustc の探し方で決まるので、気になれば別の形のものを外す。PowerShell 7 だけは
  入れ方を問わず認め、版も比べない (下の「PowerShell 7 (入れ方を問わず認める)」)
- Git for Windows を入れると、Windows の Claude Code が Git Bash を見つけて使えるようになる
- 前の bootstrap (ADR 117 より前は、どの形でも Build Tools と rustup を入れていた) で入れた Build Tools と rustup は、既定の形で流し直しても消さない
  (`-Check` の表に出なくなるだけ)。runner は配った exe で動くので、minimum の PC で要らなければ手で外す: `winget pin remove --id Rustlang.Rustup`・
  `winget uninstall --id Rustlang.Rustup` (`%USERPROFILE%\.cargo` と `%USERPROFILE%\.rustup` も消してよい)、Build Tools は `winget pin remove --id
  Microsoft.VisualStudio.2022.BuildTools` の後に「アプリ」の一覧か Visual Studio Installer から外す。後で build したくなったら `-Rust` で入れ直す

### PowerShell 7 (入れ方を問わず認める)

bootstrap は PowerShell 7 を、入れ方を問わず (MSI・MSIX (Microsoft Store・winget)・PATH のほかの pwsh)、`7.6.0` より古くなければ入っている
とみなす。版を固定した版と比べず、pin も見ない (Microsoft Store の MSIX は Store が上げるので、版も pin も揃えられない)。ただし普段のアカウントが
管理者でない PC は、MSIX でない PowerShell 7 も要る (下の「管理者でない PC」)。

- 見る順: 新しい窓の PATH (レジストリのマシン → ユーザーの `Path`) のディレクトリごとの `pwsh.exe` → MSI の既定の置き場所
  (`C:\Program Files\PowerShell\7\pwsh.exe`) → MSIX の実行エイリアス (`%LOCALAPPDATA%\Microsoft\WindowsApps\pwsh.exe`)。最初に見つかった
  ものの `pwsh --version` を読み、表に版と入れ方 (MSIX・MSI。ほかの形はパス) を出す。runner と herdr-app は PATH の `pwsh` を起こすので、
  PATH の外 (後ろの 2 つ) でだけ見つかったときは ⚠ で、そのディレクトリをユーザーの `Path` に足すよう ※ で出す
- `7.6.0` より古い (7.4 (LTS) と 7.5 は 2026-11-10 でサポートが終わった。dotfiles の PowerShell のテストも 7.6 で流す)・版が読めない
  ときは ⚠ (※ の手順で、入れた形のまま上げるか、外してから流し直す)
- 入っていなければ、固定した版 (`-PwshVersion`) を winget で入れる。普段のアカウントが管理者の PC は MSIX (ユーザー単位に入るので UAC は
  出ない)、管理者でない PC は MSI (下の「管理者でない PC」)。入れた直後に `winget pin add --id Microsoft.PowerShell --exact --version 7.6.*` を
  足す (7.6 の線に留める gating の pin。`winget upgrade --all` は 7.6 の中でだけ上げる)。ほかの形で入っていた PowerShell 7 には pin を足さない
- 7.6 の MSIX は package `Microsoft.PowerShell-LTS` で、Microsoft Store の「PowerShell-LTS」と同じ。Store の自動更新が 7.6 の新しい版へ
  上げうる (winget の pin は Store の更新を止めない)。7.7 からの MSIX は別の package `Microsoft.PowerShell` (Store の「PowerShell」と同じ)
  なので、7.6 の MSIX がそちらへ上がることは無い。2 つが並んで入ると実行エイリアス `pwsh.exe` を取り合う (設定 → アプリ → アプリの
  詳細設定 → アプリ実行エイリアス で、どちらを使うかを選ぶ)

管理者でない PC (普段のアカウントが管理者でなく、UAC の確認で別の管理者のアカウントの資格情報を入れる PC):

- 普段のアカウントが管理者かは、今のトークンのグループの SID (`WindowsIdentity` の Claims の `groupsid` と `denyonlysid`) に
  BUILTIN\Administrators (`S-1-5-32-544`) があるかで決める。UAC で権限を落とした管理者のトークンにも deny-only のグループとして入るので、
  管理者とみなす。読めなければ管理者でないとみなす (MSI はどちらの PC でも動く)
- 管理者でない PC では、UAC で昇格した側が別の管理者のアカウントになり、その側では MSIX の pwsh を起こせない ([PowerShell 7 の MSIX の限り](#powershell-7-の-msix-の限り))。
  そのため PowerShell 7 は MSI (マシン単位。どのアカウントからも起こせる) で入れる。per-machine の MSI なので `--silent` を付けず、UAC で
  管理者の資格情報を入れる。MSI には `USE_MU=0 ENABLE_MU=0` を渡し、Microsoft Update の更新に入れない (どちらも既定は 1。版の線は winget の
  pin で留め、Windows Update の設定にも触らない)
- PowerShell 7 が MSIX でしか見つからない (PATH のディレクトリと MSI の置き場所に MSIX でない pwsh が無い) ときは、表の行を ⚠ (入っていない
  もの。`-Check` の終了コード 3) にし、見つかった版と入れ方・MSI も入れること・そのわけを出す。引数なしで流すと MSI を足す (MSIX が古い・PATH の
  外でも、MSI の置き場所はマシンの PATH に入り、新しい窓ではユーザーの PATH の実行エイリアスより先に当たる)。このときだけ `--force` を付けて直に
  入れる: winget の install は、入っている package (MSIX も `Microsoft.PowerShell` に結ばれる) が見つかると upgrade に替わり、`--version` が入って
  いる版より新しくなければ止まり、新しくても入れ方 (MSIX → MSI) を替えない (`winget install --help` の文: 既定では入っているかを見て upgrade を
  試み、`--force` で直に入れる)。入っていない PC には付けない (`--force` は、安全に関わらない問題も越えて続ける意味も持つ)
- MSIX と MSI が並んで入っていても、入れた直後の `winget pin add --id Microsoft.PowerShell --exact --version 7.6.*` は落ちない (`--id` を渡した
  pin add は入っているものを探さず、available の package に付ける。winget-cli の PinCommand.cpp)。7.7 には MSI が無いので、MSI が 7.7 へ上がることも無い
- 普段のアカウントが管理者の PC は、今までどおり入れ方を問わず認める (MSIX だけでも揃っている。昇格しても同じアカウントなので、MSIX の pwsh を起こせる)

#### PowerShell 7 の MSIX の限り

MSIX は使う人ごとに登録され、実体は `C:\Program Files\WindowsApps\<package>\` の下にある (版が変わると置き場所も変わり、決まった入口は
実行エイリアスだけ)。

- 登録の無いアカウント (SYSTEM・サービス・別のユーザー) からは見えない。実行エイリアスはその人の `%LOCALAPPDATA%` にあり、WindowsApps の
  下の実体も、package の登録の無いアカウントでは起こせない見込み (package の置き場所は、その package として動くプロセスにだけ実行を許す)
- `Install-OpenSSH`・`Install-Sshd` は、自分を UAC で昇格し直す。同じアカウントのまま昇格すれば MSIX の pwsh でも動くが、UAC の確認で別の
  管理者のアカウントの資格情報を入れる PC (普段のアカウントが管理者でない) では、昇格した側で MSIX の pwsh を起こせない。そのため、昇格し直す
  host を次のように選ぶ:

  | 今の pwsh | MSI の pwsh (`C:\Program Files\PowerShell\7\pwsh.exe`) | 普段のアカウント | 昇格し直す host |
  | --- | --- | --- | --- |
  | MSIX (WindowsApps の下) | ある | 問わない | MSI の pwsh |
  | MSIX | 無い | 管理者 | 今の pwsh (MSIX) |
  | MSIX | 無い | 管理者でない | 起こさない (UAC を出さずに止め、bootstrap を流し直すよう ※ で出す) |
  | MSI・Windows PowerShell 5.1・ほかの pwsh | 問わない | 問わない | 今の pwsh |

  管理者でない PC には bootstrap が MSI を入れる ([PowerShell 7 (入れ方を問わず認める)](#powershell-7-入れ方を問わず認める))。bootstrap を
  流さない PC は、MSI を手で足し、新しい窓で流し直す。MSI の置き場所はマシンの PATH に入り、新しい窓では
  ユーザーの PATH の実行エイリアスより先に当たる:

  ```powershell
  winget install --id Microsoft.PowerShell --exact --source winget --version 7.6.11.0 --installer-type wix --custom "USE_MU=0 ENABLE_MU=0" --force   # UAC が出る
  ```

  `--force` を付けるのは、入っている MSIX があると、winget が install を upgrade に替えて止まるため (MSIX から MSI へは替えない。`winget install --help`
  の文: 既定では入っているかを見て upgrade を試み、`--force` で直に入れる)

- 昇格した側 (UAC で資格情報を入れた別の管理者のアカウント) には、winget (App Installer) が登録されていないことがある。winget は Windows に
  サインインしたときに使う人ごとに登録されるので、その PC に一度もサインインしていないアカウントには無い。`Install-OpenSSH` (winget の
  install・upgrade) と `Install-Sshd` (winget download) は、昇格した側で winget が見つからなければ、そのアカウントと手をログに ※ で書いて
  止まる (登録はしない。別のアカウントの状態を変えるため)。手は、そのアカウントでその PC に一度サインインするか、そのアカウントの管理者の
  PowerShell (Windows PowerShell を「管理者として実行」で開き、UAC でそのアカウントの資格情報を入れる) で次を打つ (Microsoft の winget の文書の手):

  ```powershell
  Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe
  ```

- MSIX の pwsh からは DISM の cmdlet (`Add-WindowsCapability`・`Remove-WindowsCapability`・`Enable-WindowsOptionalFeature` など) が
  `Class not registered` で落ちる。dotfiles の script はこれらを打たない。※ で「管理者の PowerShell で打つ」と案内するものは、管理者の
  Windows PowerShell (5.1) で打つ
- `$PSHOME` (WindowsApps の下) には書けない。dotfiles が使う `$PROFILE` (CurrentUserCurrentHost) はドキュメントの下なので影響しない

### 古い Git と gh を上げる (-Upgrade)

入っている Git for Windows (と `-Gh`・`-Private` で入れた GitHub CLI) が固定した版より古いときは、runner の `dotfiles apply` の手順 `bootstrap` が
`Install-Bootstrap.ps1 -Upgrade` (ホストの形に合わせて `-Gh`・`-Private` も付ける) を流して上げる。固定した版を上げた PR が merge された後は、
Windows で `dotfiles --self-update apply` を流し、UAC の確認で「はい」を押すと揃う (経緯は dotfiles-private の ADR 161
(`docs/adr/161_win_runner_git_gh_upgrade_*`))。

- `-Check` は、古い Git・gh の行を ⚠ で「→ 上げる (-Upgrade。…)」と出し、締めの行に「→ -Upgrade で上げる」を足す (終了コードは 1)。`dotfiles check`・
  `dotfiles apply --dry-run` は apply で上げると出すだけで、上げない。ほかの差もあれば、今までどおり引数なしで bootstrap を流す行も出す
- 上げるのは、入っている版が固定した版より古いときだけ。新しい版は下げない (`-Check` は ⚠ と、下げる手の ※ を出す)。入っていないものは入れない
  (入れるのは引数なしの bootstrap)。PowerShell 7・Build Tools・rustup は上げない (下の「版のずれを手で揃える」)
- 上げる前に、道具の入れ先 (`C:\Program Files\Git`・`C:\Program Files\GitHub CLI`) の下の exe から動いているプロセス (Git Bash・`git`・`gh`・
  `ssh-agent` など) を探し、あればその道具は上げずに、PID・名前・パスを並べる。runner を Git Bash の中から流したときは、その bash にも印を付け、
  PowerShell の窓で流し直すよう ※ で出す。閉じてから `dotfiles apply --steps bootstrap` を流し直す
- 道具ごとに、System32 の Windows PowerShell を UAC で昇格させて `winget upgrade --id <ID> --exact --version <版> --include-pinned` を打つ
  (UAC の確認は道具ごとに 1 回。runner は先に、UAC の確認が出ると出す)。Git には `--custom /SKIPIFINUSE=1` を足す: Git の installer は、入れ先の
  ファイルを使うプロセスがあれば、何も変えずに終わる (昇格した側から見るので、runner から見えない別のユーザーや昇格したプロセスも見る)。gh は
  MSI (`--installer-type wix`) を名指しする。昇格した側の窓は隠すので、winget の出力は終わってからまとめて出す
- UAC の確認で「はい」を押さなかった・出せなかった (SSH の会話など)・昇格した側のアカウントに winget が無いときは、残りの道具では試さずに ⚠ で
  止まり、ほかの手順は続ける。SSH の会話の中 (`SSH_CONNECTION`・`SSH_CLIENT` がある) の runner は、`-Upgrade` を流さずに知らせる
- UAC の確認には期限がある: `-Upgrade` を始めてから 15 分を過ぎたら、次の道具では UAC の確認を出さない。昇格した側も、期限を過ぎてから「はい」を
  押されたら winget を打たずに終わる (待つのをやめた後に押されて、installer が裏で走り、後の手順や別の道具の git と重ならないように)。そのときは
  ⚠ (UAC の確認を待ちきれなかった) を出す。流し直して、出たらすぐ「はい」を押す
- pin は外さない (`--include-pinned` で越える。[winget の pin](#winget-の-pin))。上げた後に読み直し、上げる前にあった pin が無くなっていれば
  足し直す (前から無かった pin は足さない。足すのは引数なしの bootstrap)
- 上げた後に版を読み直し、固定した版になっていなければ ⚠ を出す (winget が 0 で終わっても版が変わらないのは、Git の installer が使われている
  ファイルを見て止めたとき)。使われていて入れ替えられなかったファイルが再起動を待っていれば (winget の `0x8A150109`・入れ先の下の
  `PendingFileRenameOperations`。版を読み直す前の exe が入れ替えを待っていて、版が古いままのときも)、Windows を再起動するよう ⚠ で出す
- runner は `-Upgrade` を 1800 秒まで待つ (UAC の確認の期限 15 分に、期限の間際に押した installer を落として入れる間を足した長さ)。時間切れで
  止めるのは runner の起こした PowerShell と、その昇格していない子孫だけで、期限の内に「はい」を押した (UAC で昇格した) winget は裏で続く。デスクトップに UAC の確認が残っていれば、閉じてから
  流し直す (期限を過ぎていれば、押しても何もしない)
- 引数なしの bootstrap で、残ったのが古い Git・gh だけのときは、終了コードは 1 のまま、次に打つコマンド (`dotfiles apply` の起こし方) も出す
  (手順 `bootstrap` が上げる)
- 手で流すときは、普通の (管理者でない) PowerShell で (`-Private` はそのホストの形に合わせる。既定の形は付けない):

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File $HOME\ghq\github.com\pollenjp\dotfiles\win\bootstrap\Install-Bootstrap.ps1 -Upgrade -Private
  ```

  終了コードは 0 = どれも上げた・上げるものが無い、1 = 上げられなかった・再起動を待つものがある、2 = winget が無い・思わぬ例外。管理者の
  PowerShell と x64 でない CPU では何も変えない (bootstrap と同じ)。`-Check` と一緒に渡すと `-Check` になる (何も変えない)

### 版のずれを手で揃える

固定した版を上げた PR が merge された後、入っている Windows では `-Check` が版のずれを ⚠ で出す (runner の `dotfiles check` も、bootstrap の
手順の行で同じずれを出す)。古い Git for Windows と GitHub CLI は runner が上げる ([古い Git と gh を上げる (-Upgrade)](#古い-git-と-gh-を上げる--upgrade))。
runner が上げられないとき (使っているプロセスを閉じられない・UAC の確認を通せない PC) と、Build Tools・rustup は手で揃える。bootstrap が足した
pin があるので、版を名指しした upgrade には `--include-pinned` を付ける (付けないと pin に止められ、終了コード `0x8A150068` で落ちる。
[winget の pin](#winget-の-pin)):

```powershell
winget upgrade --id Git.Git --exact --version <版> --include-pinned
winget upgrade --id GitHub.cli --exact --version <版> --include-pinned                       # -Gh・-Private で入れた PC だけ
winget upgrade --id Microsoft.VisualStudio.2022.BuildTools --exact --version <版> --include-pinned   # UAC が出る
winget upgrade --id Rustlang.Rustup --exact --version <版> --include-pinned --custom "--default-host x86_64-pc-windows-msvc --default-toolchain none"
```

- pin は付いたまま残る (上げた後に足し直さなくてよい)。bootstrap の `-Check` の ※ の行も、同じコマンドを出す
- 下げるときは `winget uninstall --id <ID>` の後に bootstrap を流し直す (固定した版で入れ直す)
- Git・gh は、使っているプロセス (Git Bash・Windows の Claude Code の会話など) を閉じてから
- PowerShell 7 は版を揃えない (`7.6.0` より古くなければよい。[PowerShell 7 (入れ方を問わず認める)](#powershell-7-入れ方を問わず認める))。
  `7.6.0` より古いときは、bootstrap の ※ の行のとおり、入れた形のまま上げるか、外してから流し直す

### bootstrap の固定した版の新しい版が出たとき

5 つの版も、ほかの Windows のアプリと同じく新しい版の知らせに乗る ([winget の新しい版を確かめる](#winget-の新しい版を確かめる)・
[固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。runner の手順 `pin-updates` の知らせは、Windows の ghq に dotfiles の clone がある
(bootstrap を流した) マシンでだけ出る。

- 出た日は、`git` が GitHub (`git-for-windows/git`) の release (tag `v<X.Y.Z>.windows.<N>` を winget の版 `X.Y.Z` (N が 1) か `X.Y.Z.N` に
  突き合わせる)、`gh` が GitHub (`cli/cli`) の release、`pwsh`・`vs-buildtools`・`rustup` が winget-pkgs に載った日
- `pwsh` (PowerShell 7) は 7.6 の線 (`7.6.` で始まる版) だけを読む (`nix/scripts/check-winget-version.sh` の `series_re`)。7.7 からの版は MSI が
  無く、MSIX は別の package (`Microsoft.PowerShell`) なので、bootstrap が入れる 7.6 (管理者の PC は MSIX の `Microsoft.PowerShell-LTS`、管理者で
  ない PC は MSI) の上げ先にならず、見送りの一覧に書かなくても知らせない。上げた版は、PowerShell 7 の入っていない Windows に bootstrap が入れる
  版になる (入っている Windows の PowerShell 7 は揃えない)。次の LTS などに移すときは、その版の MSIX の package の名前 (winget-pkgs の manifest の
  `PackageFamilyName`) と MSI があるか (管理者でない PC に入れる) を確かめ、`series_re`・
  runner の `WingetSpec` の `series`・固定した版を一緒に上げる (入れた直後に足す pin の線は、固定した版から決まる)
- 上げるとき: release notes を読み、`bootstrap/Install-Bootstrap.ps1` の名前ごとの param の既定値と、上の道具の表の版 (PowerShell 7 は
  「PowerShell 7 の MSIX の限り」の MSI のコマンドの版も) を新しい版にし、
  `Install-Bootstrap.Tests.ps1` を流して PR を出す (`winget-versions` が、書いた版が winget にあるかを確かめる)。Build Tools はワークロードと
  部品の ID (`Workload.VCTools`・`VC.Tools.x86.x64`・`Windows11SDK.26100`) が残っているか、rustup は `--default-host`・
  `--default-toolchain none` と自己更新の止めが効くかも見る。merge の後、入っている Windows の Git・gh は、`dotfiles --self-update apply` で
  runner が上げる ([古い Git と gh を上げる (-Upgrade)](#古い-git-と-gh-を上げる--upgrade))
- 見送るとき: `bootstrap/skipped-versions/<名前>.txt` に「版 理由」を 1 行足して commit する

### Install-Bootstrap.ps1 を書くときの注意

- BOM 付きの UTF-8 で保存する。新しい Windows には Windows PowerShell 5.1 しか無いので、PowerShell 7 にしか無い書き方 (`??`・`?.`・
  三項演算子・`&&`・`||`・`-AsHashtable`・3 引数の `Join-Path`) を使わない (`Install-Bootstrap.Tests.ps1` が見る)
- winget の出力は UTF-8 で読む (`Invoke-Winget` が `Invoke-Native -Utf8` を通す)。bootstrap を流す Windows PowerShell 5.1 の窓は、日本語の Windows では
  コンソールの文字コードが CP932 で、そのまま読むと進み具合の帯 (█▒) が「笆遺毎」に化けて除けず、日本語のメッセージ (取り消しの「…: 1602」も) が化ける
- `Start-Process` に `-Wait` を付けない (5.1 の `-Wait` は子孫のプロセスまで待つ)。`-PassThru` で handle を掴んで `WaitForExit()` で待つ (試験が見る)
- 固定した版は param の既定値 (`[string]$GitVersion = '<版>'` の形の行)、パッケージ ID は 1 行ずつの変数 (`$gitPackageId = '<ID>'`)。
  `nix/scripts/check-winget-version.sh` がこの行を読む
- 副作用の無い関数と、Windows に触る関数を偽物に差し替えた流れは `bootstrap/Install-Bootstrap.Tests.ps1` で確かめる (Linux の pwsh。
  [PowerShell のテスト](#powershell-のテスト))。winget・UAC・vswhere・gh のログイン・clone の本物の動きは、Windows の実機で `-Check` と
  本番を打って確かめる

## runner (Windows の側で確かめて揃える)

`runner/` は Windows の側から Windows の環境を作る Rust の runner (`dotfiles-win`)。前に WSL の setup が流した Windows の手順
(`nix/scripts/bootstrap-windows-*.sh`。order 90〜99。WSL の側はやめた) を 1 つずつ写したもの。経緯は
[ADR 058](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/058_win_runner_bootstrap_20261115T225331JST/README.md) §2 H・I と
dotfiles-private の ADR 060 (`docs/adr/060_win_runner_core_*`)。

- `dotfiles apply` は、このホストで on の手順を全部流す (前のホストの値の `[runner] enable` はやめた。書いてあっても止めず、check・apply の表の前の
  ※ の行と表の `host` の `·` の行で消すように知らせるだけで、終了コードは変えない。値が `false` でも効かない)
- 流すのは、bootstrap が clone した dotfiles (`%USERPROFILE%\ghq\github.com\pollenjp\dotfiles`) の HEAD の runner に合う exe。PowerShell の
  `dotfiles` 関数 (`powershell/dotfiles.ps1`) が clone の launcher (`powershell/Invoke-DotfilesRunner.ps1`) を呼び、launcher が CI の作った exe を
  GitHub の Release から落として起こす (合う exe が無ければ、cargo があれば `win\runner` で `cargo run --quiet --release --locked` で build する。
  [後述](#runner-の-exe-release))。clone を pull すれば、次の呼び出しから新しい clone に合う exe で動く。runner は clone を取得しない。clone を
  進めるのは `dotfiles --self-update` ([後述](#clone-を進める-dotfiles---self-update))

### runner を流す

```powershell
dotfiles --self-update apply           # clone を進めてから揃える (後ろの引数は runner に渡す。下の「clone を進める」)
dotfiles list                          # 手順と、このホストでの on/off・runner に移したか
dotfiles check                         # 手順を確かめる (何も書かない。既定は並列、--jobs 1 で直列)
dotfiles check --jobs 1                # 従来の直列実行 (共有キャッシュなし) で確かめる
dotfiles check --steps files,ntn       # 手順を id で絞る (PowerShell が配列にした files,ntn は dotfiles 関数が , でつなぎ直す)
dotfiles apply --dry-run               # apply がすることを出す (何も書かない。既定は並列)
dotfiles apply                         # 揃える (ホストの値が無い・2 つあれば止まって 1。既定は 2 フェーズ、--jobs 1 で従来の直列)
dotfiles apply --jobs 1                # 従来の 1 フェーズ直列実行 (共有キャッシュなし) で揃える
dotfiles apply --steps files --force   # files の衝突 (Windows 側で変わっていた) も上書きする
dotfiles import terminal --into $wt    # Windows Terminal の衝突したキーの値を、worktree $wt の managed.json へ取り込む (PR の手順は「Windows Terminal の設定が衝突したら」)
dotfiles import fancyzones 'wide-3col' --into $wt  # PC の FancyZones のレイアウトを名前で選び、worktree $wt へ写す (名前は繰り返せる。PR の手順は「FancyZones」)
dotfiles import international --into $wt  # 日付と時刻の形式の衝突した値を、worktree $wt の managed.json へ取り込む (PR の手順は「日付と時刻の形式が衝突したら」)
dotfiles import google-ime --into $wt  # Google 日本語入力の設定と公開の辞書を worktree $wt の、ほかの辞書を dotfiles-private のテキストへ取り込む (PR の手順は「Google 日本語入力」)
dotfiles check --steps google-ime --show-words  # Google 日本語入力の辞書の衝突で語の diff も出す (自分の端末で打つ)
dotfiles manifest                      # manifest.toml を検証する (--json は置き先を解いた計画)
```

- 最後に手順ごとの表 (⚠ = 直すことがある・✔ = 揃っている・↷ = このホストでは off・· = 知らせるだけ (前提がまだ無いので流さない・固定した版より新しく、出てから 7 日以上たった版がある (`pin-updates`)・ホストの値のやめた設定)) と、種類ごとの締めの行を出す
- 表の ※ の行の頭の段の印 (`[段 1: コマンド]`・`[段 2: 画面]`・`[段 3: 人]`) は、誰が直すか。段 1 はコマンドで済む (Claude Code が流してよい)、
  段 2 は設定の画面でだけ変えられる (Claude Desktop の computer use か人の手)、段 3 は初めから人の手 (秘密の値・UAC の「はい」・再起動・組織の
  管理者に聞く)。コマンドで済んでも UAC の確認が出るものは段 1 にして、字に UAC と書く (「はい」は人が押す)。行の末尾の印は、その行の ※ の
  うちいちばん人の手が要る段。新しい PC の手順書 (dotfiles-private の `docs/runbooks/new-pc-windows.md`) の段の表と同じ分け方
  - 印を付けているのは、新しい PC の流れで出る ※: `alt-tab`・`onedrive-removal`・`privacy-user`・`privacy-machine`・`power`・`wsl`・`tailscale-unattended` の ps1 の ※ の行と、
    `openssh`・`claude-desktop` の ※ (runner の表の字)、Windows にしか無い設定の手順 (ensure の型) の直し方と再起動の行、`-Check` の打ち方の行、
    UAC の確認が残ったときの行。ほかの手順の ※ には、まだ付けていない (印が無ければ、手順書の段の表に照らして読む)
  - ps1 に ※ の行を足すときは「※ [段 N: …] …」と書く (runner の試験 `new_pc_notes_carry_a_tier` が、上の 6 つの ps1 (`privacy-user` と `privacy-machine` は同じ ps1) の ※ の行に印があるかを見る)
- 出す先が端末なら色を付ける (nix の setup.sh と同じ割り当て: ⚠ の行と ⚠️ の締めの行は太い黄 (落ちた・止めたものは赤)・runner が動けないときと
  `dotfiles manifest` の誤りの stderr の `!!` の行は赤・✔ は緑・↷ と · は薄く・見出しは太字・手順の途中の `!!` の行は黄。※ の行と pwsh の手順の出力には
  付けない)。パイプやファイルに流すときと、環境変数 `NO_COLOR` が空でないときは付けない (色の字が `←[1;33m` のように化ける端末では `$env:NO_COLOR = '1'`)
- 終了コードは bootstrap と同じ: 0 = 直すことが無い・3 = 入っていない・無いものだけ (apply で揃う)・1 = ほかに直すことがある (足りない・
  ずれている・runner では直らない差・落ちた手順・apply を止めた)・2 = runner が動けない (引数・ホストの値・`groups.json` の誤り、Windows の
  環境変数が無い)
- `dotfiles apply` の全手順完走時 (`--dry-run`・`--steps` 部分実行、および `Failed`/`Blocker`/`Missing`/`Fix` が残る未完走時を除く) に、
  Linux・WSL・macOS と同じ形式・同じホーム相対パスの `%USERPROFILE%\.local\state\dotfiles\applied.json` へ適用済みの `version`・`commit`・`updated_at` を
  原子的に記録する (既存の `applied_migrations` は保持する。`migrations/` と `tools/dotfiles-migrations` を使った `/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single` の
  アップグレード差分確認に使う。形式は `migrations/README.md`)
- 1 つの手順が落ちても、残りの手順も流す (ps1 は clone の中のものを呼ぶので、files に頼らない)
- `dotfiles import <id>` (`terminal`・`fancyzones`・`international`・`google-ime`) は、Windows 側の値を repo のファイルへ写し、PC の設定の
  ファイル (settings.json など) やレジストリには書かない (terminal・international・google-ime は runner の記録を取り込んだ値にする)。repo のファイルに commit して
  いない変更があると止まる。`-` で始まるレイアウトの名前は `--` の後ろに書く
- `--into <dir>` で書き先の dotfiles の checkout か worktree を選ぶ (4 つとも。既定は runner の clone)。runner の clone (main の checkout) に
  書くと、commit していない変更が残って `dotfiles --self-update` の pull などの邪魔になるので、worktree を切って取り込み、PR にする
  (手順は各節: [カスタムレイアウト](#カスタムレイアウト)・[Windows Terminal の設定が衝突したら](#windows-terminal-の設定が衝突したら)・
  [日付と時刻の形式が衝突したら](#日付と時刻の形式が衝突したら)・[Google 日本語入力](#google-日本語入力))。`--into` の先に手順の書くファイル
  (`custom-layouts.json`・`managed.json`・`config.txtpb`) が無い・git の checkout でないときは、何も書かずに止まる。commit していない変更も `--into` の先で
  確かめる。`--into` を省いて runner の clone に書いたときは、clone の変更を戻す行と worktree へ取り込み直す手順を出す。google-ime の辞書は、`--into` の先の
  公開の辞書 (`win/google-japanese-input/dictionaries/`) に同じ名前の TSV がある辞書だけをそこへ書き、ほかは `--into` によらず dotfiles-private の clone に書く
- `--show-words` (check と apply) は、google-ime の辞書の衝突で語の diff も出す (付けなければ辞書ごとの行の数だけ)。辞書の語が出るので、自分の端末で打つ
  (Claude などのログに残る場所では流さない)
- `--jobs <N>` (check と apply) は、並列実行数 (1〜16 の整数。既定は CPU 論理コア数に応じた 4〜6。`0`・17 以上・整数以外は終了コード 2。並列に起こす pwsh が増えるだけで速くならないので、上限を置く)。`--jobs 1` で共有キャッシュを使わない従来の 1 フェーズ直列実行に戻せる
  - `check`・`apply --dry-run` は選択された全手順を並列実行し、手順ごとに一時バッファへ書いてから規定順 (`order`・`<id>.sh` 順) で出すため、出力・締めの表・終了コードは直列実行と同じになる。重複する環境確認 (ユーザーの PATH・ユーザー環境変数・`$PROFILE`・`ask-reason`・`hc`/`herdr-app` の skill・`gh auth token`・`git status`) と `winget` の一括取得 (`winget --version`・`winget list`・`winget pin list`) を 1 回の実行中で共有し、`pin-updates` を先行投入する
  - 並列に確かめる間 (`check`・`apply --dry-run` と、`apply` の Phase 1。10 秒ほど手順の出力が出ない) は、stderr が端末なら、進み具合 (`確かめている: 37/112 手順 (並列 6・8 秒) 待ち: pin-updates`。待ちは、まだ終わっていない手順のうち最初に始めたもの) を 1 行で書き直し、終えたら消す。stdout には何も足さないので、出力は進み具合を出さないとき・直列と同じ。stderr がパイプ・ファイル (CI など) なら出さない
  - Ctrl+C・Ctrl+Break・窓を閉じて止めても、並列に確かめる間に置く `winget` の一時 JSON (`%TEMP%\dotfiles-win-winget-cache-*.json`。`DOTFILES_WINGET_CACHE_FILE` で ps1 に渡す) は消してから終わる (タスク マネージャーなどで外から落とされたときは残る)
  - `apply` 本番 (`jobs > 1`) は **2 フェーズ方式** で動く: Phase 1 で全手順を並列 `check` (共有キャッシュ付き) し、Phase 1 の終了時点で共有キャッシュと `winget` 一時 JSON を破棄してから、Phase 2 で差分あり・常時実行が必要 (`pjp` の `pjp-skills --build` など)・`--force` 対象の手順だけを従来の規定順・直列・リアルタイム出力 (`rerun_after` 維持) で `apply` する。UAC・winget・MSI・レジストリ PATH・`settings.json` 等の書き込みは Phase 2 の直列実行に閉じて競合を防ぐ
  - Phase 2 で手順が `apply` して何かを変えたら、その下流の手順 (`apply_after_steps`。`winget` の後の winget のアプリ、`openssh` の後の `sshd` など) は、Phase 1 の `check` が古いので、その場で確かめ直し (`check`)、直すことがあるときだけ `apply` する。確かめ直して直すことが無い手順は、確かめ直した出力のまま飛ばし、その下流には伝えない。何も変えなかった `apply` (ps1・ensure・bootstrap が `-Check` と同じ行を返した・記録の更新だけ) は、下流に確かめ直させない。変えたかが分からないときは、変えたとみる (下流を確かめ直す)
  - `pin-updates` は `apply` も `check` と同じこと (GitHub を読んで知らせるだけ) なので、Phase 1 の答えをそのまま使い、確かめられなかったとき (オフラインなど) も Phase 2 で問い合わせ直さない (待ちが倍にならない。確かめ直すのは、`bootstrap` が `-Upgrade` を流して gh が変わったかもしれないときだけ。`-Upgrade` は道具の 1 つでも上げられないと 1 で終わり、ほかの道具を上げたかは締めの表に出ないので、上げられなかったときも確かめ直す)
  - 並列の check の中で返らずに止まる形 (共有キャッシュの値を初期化している間に、その中から同じ値を引く・winget の同時実行の許しを
    持っている間に、また許しを取る・値を初期化している間に許しを取る (取る順は許しが先、値の初期化が後)) は、止まらずに runner の不具合
    として落ちる。stderr に
    `runner の不具合 (直す PR が要る): …` で始まる panic の文が出て、終了コード 101 で終わる (並列で流した手順の出力と締めの表は出ない。
    `apply` は書き込む Phase 2 に進まない)。直るまでは `--jobs 1` で流せる (共有キャッシュと並列を使わない)

### clone を進める (`dotfiles --self-update`)

runner は clone を取得しない。dotfiles・dotfiles-private・claude-skills・agent-skills の clone を進めるのは、PowerShell の `dotfiles --self-update`
(Linux の `~/dotfiles/setup --self-update` に当たる。経緯は dotfiles-private の ADR 104 (`docs/adr/104_win_dotfiles_self_update_*`)・
gh にログインできない PC の扱いは ADR 111 (`docs/adr/111_win_runner_without_gh_*`))。

```powershell
dotfiles --self-update                          # clone を fetch して fast-forward する (dotfiles 本体は既定で origin/dist/ready を追う)
dotfiles --self-update apply                    # 進めてから dotfiles apply (後ろの引数は、そのまま runner に渡す)
dotfiles --self-update --main apply             # dotfiles 本体の追従先を origin/main 先端にして進めてから apply
dotfiles --self-update check --steps files,ntn  # 進めてから dotfiles check --steps files,ntn
dotfiles --self-update --dry-run                # fetch して、進める commit を出すだけ (fast-forward も runner もしない)
dotfiles --self-update apply --dry-run          # 進めてから dotfiles apply --dry-run (後ろの --dry-run は runner のもの)
```

- **バイナリ公開済みポインタ (`dist/ready`) 追従** (経緯は dotfiles-private の ADR 188 (`docs/adr/188_*`)):
  `dotfiles` 本体が `main` ブランチ (upstream が `origin/main`) にいるときは、既定で CI (`.github/workflows/dist-ready.yml`) が全 Windows バイナリの
  Release 完了を確認して前進させる **`origin/dist/ready`** へ fast-forward する (ローカルブランチ名は `main` のまま変えない)。PR merge からバイナリ
  公開完了までの 2〜5 分の間に未公開 commit を踏んでエラーになるのを防ぐ。`--main` を付けると従来どおり `origin/main` 先端を追う。リモートに `dist/ready`
  が無い場合 (初回移行前など) は自動で `origin/main` へフォールバックし、案内を 1 行出す。`--main` 実行後や手動 `git pull` 後などでローカル `main` が
  `origin/dist/ready` より先行しているだけ (`ahead > 0 && behind == 0`) のときは ⚠ にせず「最新 (`dist/ready` より N commit 先行)」として正常通過する
  (分岐しているときは従来どおり ⚠)。`dotfiles-private`・`agent-skills-private` (`claude-skills`)・`agent-skills` と、`dotfiles` の `main` 以外の
  ブランチは従来どおり `@{upstream}` を追う
- 進めるのは `%USERPROFILE%\ghq\github.com\pollenjp\` の 4 つの clone (bootstrap が clone する所)。ローカルの事前確認のあと、fetch できる clone の `git fetch` を並列で流してから、clone ごとに規定順で fast-forward して進めた commit を出す (新しい順に 15 まで)。GitHub の remote は gh の資格情報 (HTTPS) で通し (bootstrap の clone と同じ組。SSH の鍵は使わず、
  origin の URL も git の設定も書き換えない)、git にも Git Credential Manager にも対話のプロンプトを出させない (資格情報が無ければ、待たずに ⚠ になる)
- gh が無い PC (既定の形の bootstrap で揃えた PC) は、GitHub の remote を資格情報なしの HTTPS で取る (見出しにそう出る)。public な dotfiles は取れる。
  gh があってログインしていなくても、public な repo は資格情報を求められないので匿名で取れる
- private な repo (dotfiles-private・claude-skills) の clone が無いのは、「このホストでは使わない」の `·` にし、終了コードを変えない (締めの ⚠️ の行にも
  出さない)。使う PC は `-Private` の bootstrap で clone する。dotfiles の clone が無いのは ⚠
- public な agent-skills の clone が無ければ、資格情報なしの HTTPS で clone する (bootstrap の既定の形の clone と同じ組。public なので gh も UAC も要らない。
  `--dry-run` では clone すると出すだけ)。どの形の bootstrap も clone するが、足す前に bootstrap を流した PC には無いため。git が無い・clone が落ちたら ⚠
- 未 commit の変更がある (未追跡のファイルは数えない)・detached HEAD・upstream が無い・fetch が落ちた・fast-forward できない (ローカルにだけ commit が
  ある・進めると上書きされる未追跡のファイルがある)・clone が無い (dotfiles)・git の repo でない clone は、⚠ で直し方を出して進めず、ほかの clone と runner は続ける
  (Linux の setup と同じ扱い)。runner を流したら、⚠ は runner の出力の後にもう一度出す
- `--self-update` は最初の引数に書く。`--dry-run`・`--main` (と `-h`・`--help`) は `--self-update` の直後に書き、runner のコマンド (`apply` など) から後ろはそのまま
  runner に渡す (runner の option を runner のコマンドより前に書くと、何もせずに止まる)。`--self-update --dry-run` も fetch はする (remote-tracking の ref
  だけが進み、branch と作業ツリーは動かない)
- 終了コード: runner の終了コード (runner の引数が無ければ 0)。進めなかった clone があれば、0 と 3 を 1 にする。引数の誤り・runner が無いときは 2
- `dotfiles.ps1` が変わったら、締めに新しい PowerShell を開くよう出す (開いている PowerShell の関数・略語・キーの割り当ては、開いたときに読んだ古いまま)。
  配った写し (`%USERPROFILE%\.config\powershell\dotfiles.ps1`) がまだ古ければ、先に `dotfiles apply` で配るよう添える
- 中身は clone の中の `powershell/Invoke-DotfilesSelfUpdate.ps1` (配らない)。`dotfiles` 関数は配った写しでなく clone の中のものを呼ぶので、更新の処理を直した
  pull は、開いている PowerShell の関数が古いままでも、次の `dotfiles --self-update` から効く (その回は、pull する前に読み込んだ script のまま流れる)。runner は
  進めた後の clone の launcher で起こすので、進めた後の clone に合う exe で動く (合う exe がまだ無ければ cargo で build する。[runner の exe (Release)](#runner-の-exe-release))

`--self-update` を知らない古い `dotfiles` 関数 (この節を足す前に開いた PowerShell・配った写しがまだ古い PC) では、runner が「`--self-update` は PowerShell の
dotfiles 関数が受け持つが、…古いもの」(runner も古ければ「知らないコマンドです: --self-update」) で止まる。そのときは一度だけ手で進めて配る:

```powershell
foreach ($r in 'dotfiles', 'dotfiles-private', 'claude-skills', 'agent-skills') {
    git -c url.https://github.com/.insteadOf=git@github.com: -c credential.helper= -c 'credential.helper=!gh auth git-credential' `
        -C "$HOME\ghq\github.com\pollenjp\$r" pull --ff-only
}
dotfiles apply                     # dotfiles.ps1 を配る
# 新しい PowerShell を開いて
dotfiles --self-update --dry-run   # clone が最新と出る
```

### runner の exe (Release)

runner の exe は CI ([`.github/workflows/win-runner-release.yml`](../.github/workflows/win-runner-release.yml)) が作り、public な dotfiles の GitHub の
Release に置く。PowerShell の `dotfiles` 関数は、clone の launcher (`powershell/Invoke-DotfilesRunner.ps1`。配らない。clone のものを呼ぶ) で、clone の
HEAD の runner に合う exe を落として起こす。minimum の PC に Visual Studio Build Tools と rustup が要らない (経緯は dotfiles-private の ADR 117
(`docs/adr/117_win_runner_exe_release_*`))。ハブと子の道具 (`pjp`・`pjp-hub` など) の exe も、同じ形 (key ごとの Release・sha256 と key の確かめ・
置き場の印) で Release に置き、runner の手順 `pjp-tools` が置く ([ハブと子の道具 (pjp-tools)](#ハブと子の道具-pjp-tools))。

- **key**: clone の HEAD の、`win/runner/release-key-paths.txt` に並べたパス (`win/runner`・runner が path で読む crate
  `nix/pkgs/pjp-tools/crates/pjp-render`・その crate が値 (edition・rust-version・lints) を継ぐ workspace の `nix/pkgs/pjp-tools/Cargo.toml`) の
  git の object (dir は tree・ファイルは blob) から作る 40 字。パスが 1 つならその hash (`git rev-parse HEAD:<パス>`)、2 つ以上なら
  「`<パス> <hash>`」の行 (LF で終える) を並びのままつないだ字の SHA-256 の頭 40 字 (小文字の 16 進)。runner の exe・launcher・CI
  (`.github/scripts/tree-key.sh`) が同じ式で作る。exe の中身はこのパスの中身だけで決まる (runner は `win/runner` の外のファイルを exe に埋めず、
  path で読む crate と、その crate が値を継ぐ workspace の `Cargo.toml` はこの一覧に並べる。外のファイルは動くときに clone から読む。
  `runner/tests/embeds.rs` が見る)
- **Release**: tag `win-runner-<key の頭 12 字>` (prerelease)。asset は `dotfiles-win.exe` (C ランタイムを静的にリンク。key と作った commit を埋める) と
  `dotfiles-win.exe.sha256` (`<64 字の 16 進>  dotfiles-win.exe`)。URL は `https://github.com/pollenjp/dotfiles/releases/download/<tag>/<asset>` で、
  launcher は REST API を呼ばない
- **置き場**: `%LOCALAPPDATA%\dotfiles\runner\<key>\` に exe と `.sha256` を置き、exe が `dotfiles-win.exe version` で名乗る key を確かめたら印
  `verified` (頭は確かめた exe の sha256。exe を替えたら確かめ直す) を置く。新しい方から 3 つの key のディレクトリを残し、ほかは消す。片方だけが
  残っている置き場 (exe だけを手で置いた・消しかけて止まった) は、落とした物で両方を置き換える
- **確かめ方**: 落とした exe の sha256 を `.sha256` と比べ、合うときだけ置く。置いた後に 1 回だけ `version` を打って key を比べる (起こせなければ、
  ここで Smart App Control などに止められたと分かる)。key を埋めた exe は、clone の HEAD の key が自分の key と違えば流さない (終了コード 2)
- **来歴**: CI は exe に build の attestation を作る。gh のある PC で `gh attestation verify dotfiles-win.exe -R pollenjp/dotfiles` を打てば、どの
  workflow がどの commit から作ったかを確かめられる (launcher は確かめない。gh か cosign が要るため)
- launcher は runner の引数の 1 つ目 (コマンド) の直後に `--repo <clone>` を差し込む。Release の exe の既定の clone も
  `%USERPROFILE%\ghq\github.com\pollenjp\dotfiles` (手元の build の既定は build した clone)
- `Invoke-WebRequest -OutFile` で落とすので Mark of the Web は付かず、SmartScreen も出ない。手で置いた物 (ブラウザーで落とした物) のために、sha256 を
  確かめた後に `Unblock-File` を打つ。exe は署名していないので、Smart App Control がオンの PC では止められる (cargo の産物と同じ。オフにする)

選び方 (環境変数 `DOTFILES_RUNNER`。空なら自動):

| 場面 | 自動 (空) | `exe` | `cargo` |
| --- | --- | --- | --- |
| HEAD の key の exe が置き場にある | 起こす | 起こす | `win\runner` で `cargo run` |
| 置き場に無い | 落として確かめてから起こす | 同じ | 同じ |
| key を作るパス (`win/runner`・`nix/pkgs/pjp-tools/crates/pjp-render`・`nix/pkgs/pjp-tools/Cargo.toml`) に commit していない変更がある (手元で直している) | cargo があれば build する (1 行知らせる)。無ければ ⚠ を出して HEAD の exe で流す (変更は効かない) | ⚠ を出して HEAD の exe | 同じ |
| 落とせない (Release が無い (404)・つながらない) | cargo があれば build する (1 行知らせる)。無ければ直し方を出して止まる (終了コード 2) | 止まる | 同じ |
| exe を起こせない・`version` が 0 でなく終わった (Smart App Control・App Control・AppLocker に止められた・DLL が無い) | cargo があれば build する (1 行知らせる。`%LOCALAPPDATA%` の exe を止める決まりでも、clone の中で作った exe は通ることがある)。無ければわけを出して止まる | 止まる | 同じ |
| sha256 が合わない・第 1 段または置き場の key が合わない・置き場の中身が `.sha256` と合わない | cargo があっても build に戻らずに止まる (終了コード 2。置き場を消して打ち直すと落とし直す) | 同じ | 同じ |
| 第 1 段が 404 で第 2 段 (`v<VERSION>`) へフォールバックした結果、名乗る key が HEAD と異なる | 第 1 段が未公開 (CI ビルド中) として扱い、落とした不整合ファイルを消去したうえで cargo があれば build する。無ければ CI 完了待ちの案内を出して止まる (改ざん扱いにしない) | 止まる (CI 完了待ちの案内) | 同じ |

- Release が無いのは、merge の直後で CI がまだ作り終えていない (数分待つ)・clone が古く、その key の Release が消えた (`dotfiles --self-update` で
  進める)・key を作るパス (`win/runner`・`nix/pkgs/pjp-tools/crates/pjp-render`・`nix/pkgs/pjp-tools/Cargo.toml`) を変えた commit が手元にある (push して merge するか、`Install-Bootstrap.ps1 -Rust` で build できるようにする) のどれか
- 配った exe を使えずに cargo へ回り、cargo が終了コード 101 で終わったら (Build Tools が無く build できないなど)、上の直し方を出す。rustup だけが
  入っていて Build Tools の無い PC (前の bootstrap が Build Tools で落ちた PC) は、rustup を外すと、cargo へ回らずに直し方がすぐ出る
- github.com に届かない PC は、別の PC で落とした 2 つのファイル (`dotfiles-win.exe` と `dotfiles-win.exe.sha256`) を、置き場の key のディレクトリに
  置けば使う (sha256 と key は確かめる)。PR の exe を試すときも同じ手 (gh のある PC で PR の CI の artifact `dotfiles-win-<key>` を
  `gh run download` で落とし、試す PC の clone を PR の branch にして、artifact の名前の key のディレクトリに置く。PR の CI は PR の head を build
  するので、artifact の key は PR の branch の key (`bash .github/scripts/tree-key.sh --paths-file win/runner/release-key-paths.txt`) と同じ)

公開 (CI):

- build の job (書けない token) が作って確かめ (Visual C++ の runtime の DLL を読まない・`version` の key・雛形のホストの値の `list`・launcher の通しの
  試験 (`.github/scripts/win-runner-e2e.ps1`))、artifact に上げる。公開の job (書ける token) が artifact を落とし、attestation を作って Release を
  作る (`.github/scripts/win-runner-publish.sh`)。PR では公開せず、公開の script を `--dry-run` で流す
- 公開の job が動くのは、repo の変数 `WIN_RUNNER_PUBLISH` が `true` の main の push か、main での手動の実行 (Actions の画面の「Run workflow」で
  `publish` に印) のときだけ。最初の Release は手動の実行で作り、PC で確かめてから変数を入れる
  (`gh variable set WIN_RUNNER_PUBLISH --body true -R pollenjp/dotfiles`)
- 同じ key の Release があれば作らない (launcher・workflow だけを変えた push・revert で同じ中身に戻った push)。公開してある exe と `.sha256` が合うかだけを
  見る (今回の build とはバイトで比べない。exe に作った commit を埋め、link の時刻・image の C ランタイムでも変わるので、同じ key でも build は再現しない)
- tag は、公開時点の main の HEAD を親にして tree を同じにした Release 用の commit に付ける (main の外なので、clone の `git fetch` は tag を拾わない。ビルド元の commit でなく公開時点の main の HEAD を使うのは、build 中に後続 merge で `.github/workflows/` が進んだときに `workflows` 権限を持たない `GITHUB_TOKEN` が HTTP 403 で弾かれるのを防ぐため)
- 30 日より古い `win-runner-` の Release は、新しい方から 20 本を残して消す (tag も)
- repo の設定の immutable releases を入れると、公開した exe・`.sha256`・tag を差し替えられなくなる。そのとき、消した Release の tag の名前は二度と使えない
  ので、30 日より後に同じ中身へ戻ると、その key の Release は作れない (公開の job が落ちる)。cargo の無い PC は、`win/runner` を 1 行変えて別の key に
  するまで、その commit では止まる (めったに起きない)

### ハブと子の道具 (pjp-tools)

ハブと子の道具 (入口 `pjp` と、`pjp hub`・`pjp child`・`pjp mark`・`pjp pack`・`pjp render`・`pjp mq`・`pjp agent` が起こす `pjp-hub`・`pjp-child`・`pjp-mark`・`pjp-pack`・`pjp-render`・`pjp-mq`・`pjp-agent`) は、public な
dotfiles の workspace `nix/pkgs/pjp-tools` にある。Windows には、CI ([`.github/workflows/pjp-tools-release.yml`](../.github/workflows/pjp-tools-release.yml)) が作って
GitHub の Release に置いた exe を、runner の手順 `pjp-tools` (order 54。`herdrHub`・`privateSkills`・`windowsAgy`・`windowsClaudeCode`・`windowsCodex` のいずれかのホスト) が確かめて置く。形は [runner の exe (Release)](#runner-の-exe-release) と同じで、cargo の無い PC (Build Tools と
rustup を入れない minimum の PC) でも入る。Linux は Nix の package (`nix/pkgs/pjp-tools/default.nix`)。経緯は dotfiles-private の ADR 124 (`docs/adr/124_*`)。

```powershell
dotfiles check --steps pjp-tools             # 写しと印・bin の一致を見る (何も落とさない・作らない)
dotfiles apply --dry-run --steps pjp-tools   # 落とす URL・作る cargo・写すファイル・消す古い写しを出す
dotfiles apply --steps pjp-tools             # 置く
# 初めて PATH に足した後は、新しい PowerShell で (herdr-app の中の端末なら herdr-app を上げ直してから)
pjp --version                                # pjp <版>・key=<key>・pjp-skills=<場所か 無い>
```

- **key**: clone の HEAD の `nix/pkgs/pjp-tools` の git の tree の hash (`git rev-parse HEAD:nix/pkgs/pjp-tools`)。exe の中身は workspace の中身だけで
  決まる (workspace の外のファイルを exe に埋めない)
- **Release**: tag `pjp-tools-<key の頭 12 字>` (prerelease)。asset は `pjp-tools-windows-x86_64.zip` (8 つの exe `pjp.exe`・`pjp-hub.exe`・`pjp-child.exe`・
  `pjp-mark.exe`・`pjp-pack.exe`・`pjp-render.exe`・`pjp-mq.exe`・`pjp-agent.exe` を zip の root に。C ランタイムを静的にリンクし、`pjp.exe` に key を埋める) と `pjp-tools-windows-x86_64.zip.sha256`
  (`<64 字の 16 進>  pjp-tools-windows-x86_64.zip`)。URL は `https://github.com/pollenjp/dotfiles/releases/download/<tag>/<asset>` で、REST API は呼ばない
- **置き場**: 使う exe は `%LOCALAPPDATA%\dotfiles\bin\` (agent-selector・claude-<名前>・agy-git・codex-git と同じ。置き場をユーザーの PATH の末尾に足す)。key ごとの写しは
  `%LOCALAPPDATA%\dotfiles\pjp-tools\<key>\` に、8 つの exe と印 `verified` (key・出どころ (`release` か `cargo`)・8 つの exe の sha256 の行) を置く。
  印は写しの `pjp.exe --version` が `key=<key>` を名乗るのを確かめてから付け、写しの exe を替えたら効かない (落とし直す)。新しい方 (印の時刻) から、
  今の key を含めて 3 つの key の写しを残し、ほかは消す
- **bin に写す**: 写しと sha256 が違う exe だけを写す (動いている exe も、退けてから置く)。入口の `pjp.exe` は最後に写す (ほかの 7 つが置けてから
  入口が現れる。隣の `pjp-<道具>.exe` が無い入口は終了コード 127 で終わり、ハブの hook の `pjp hub guard` が黙って効かなくなるため)。退けられずに書けなければ ⚠
  (pjp を使っている端末・会話を閉じてから流し直す)
- 落とすのと解くのは PowerShell (`Invoke-WebRequest -UseBasicParsing`・`Expand-Archive`。launcher と同じ道具)

決め方:

| key の写し | Release | cargo | する |
| --- | --- | --- | --- |
| 印 `verified` があり、`pjp.exe --version` の key が合う (印を付けた後に exe が替わっていない) | — | — | bin に写す |
| 無い (印が無い・合わない) | ある・sha256 が合う | — | 落として解き、`pjp.exe --version` の key を確かめ、印 (`release`) を付けて写す |
| 無い | ある・sha256 が合わない (`.sha256` が読めない・key が合わない・zip に exe が足りないも) | — | 使わずに止まる (cargo があっても戻らない。置いてある bin の exe はそのまま) |
| 無い | 無い (404)・届かない | ある | workspace で `cargo build --release --locked` (`RUSTUP_TOOLCHAIN` は workspace の `rust-toolchain.toml` の版、`PJP_TOOLS_KEY=<key>`) で作り、写しに入れて印 (`cargo`) を付けて写す (Release を使えなかったわけを行に添える) |
| 無い | 無い (404)・届かない | 無い | 止まる。わけと直し方を出す (下) |

- 止まっても、⚠ になるのはこの手順の行だけ (ほかの手順は進む)
- 写しの `pjp.exe --version` を起こせない・0 でなく終わる (Smart App Control・App Control・AppLocker・ウイルス対策に止められたなど) ときは、わけと
  直し方 (Smart App Control をオフにする・「保護の履歴」を見る) を出して止まる。runner の exe と違い cargo に戻らない (手元の cargo で作った exe も
  同じく止められるため)。確かめていない写しは消す
- Release が無い (404) のは、merge の直後で CI がまだ作り終えていない (数分待って `dotfiles apply` を打ち直す)・clone が main より先で、
  `nix/pkgs/pjp-tools` を変えた commit が手元にある (main に戻すか、merge まで待つ)・clone が古く、その key の Release が消えた
  (`dotfiles --self-update apply` で進める。古い key の Release は 30 日で消える) のどれか。届かないときは github.com に届くか (ネットワーク・プロキシ) を
  確かめる。cargo の無い PC で手元で作りたいなら `Install-Bootstrap.ps1 -Rust` で Build Tools と rustup を入れる
- `nix/pkgs/pjp-tools` に commit していない変更 (未追跡のファイルも) があると、key の写しを使わず・作らず、cargo で作って bin に直に置く
  (`PJP_TOOLS_KEY` は外すので、`pjp --version` は `key=` (空) を出す。写しにも印にもしない)。cargo が無ければ止まる (手元の変更は Release に無い)
- check は何も落とさず・作らず、写しと印・bin の一致を見る (写しが無ければ、bin の `pjp.exe --version` の key も添える)。dry-run は打つもの
  (落とす URL・作る cargo・写すファイル・消す古い写し) を出す。どちらも Release があるかは見ない (ネットワークに出ない)
- PATH は新しい端末から効く (herdr-app とその中の端末・動いている Claude Code には効かない)

公開 (CI) の決まりは runner の exe と同じ (上の「公開 (CI)」)。違うのは次だけ:

- build の job は 8 つの exe を作り、Visual C++ の runtime の DLL を読まないこと (`dumpbin /dependents`)・zip を解いた `pjp.exe --version` の key・
  `pjp-hub.exe --help` と `pjp.exe render --version`・`pjp.exe mq --version`・`pjp.exe agent level` が 0 で終わることを確かめ、zip と `.sha256` を artifact (`pjp-tools-<key>`) に上げる。公開の script は
  `.github/scripts/bin-release-publish.sh --id pjp-tools` (agent-selector 等と共通)
- 公開の job が動くのは、repo の変数 `PJP_TOOLS_PUBLISH` が `true` の main の push か、main での手動の実行 (Actions の画面の「Run workflow」で `publish`
  に印) のときだけ。最初の Release は手動の実行で作り、PC で確かめてから変数を入れる (`gh variable set PJP_TOOLS_PUBLISH --body true -R pollenjp/dotfiles`)
- attestation は zip に作る (`gh attestation verify pjp-tools-windows-x86_64.zip -R pollenjp/dotfiles`)
- 30 日より古い `pjp-tools-` の Release は、新しい方から 20 本を残して消す (tag も)。公式 SemVer Release (`v*`) は削除対象外で永久保存される
- PR の exe を試すときは、clone を PR の branch にして、cargo のある PC で `dotfiles apply --steps pjp-tools` を流す (PR の key の Release は無いので
  cargo で作る)。runner の exe と違い、置き場に手で置いた zip・exe は使わない (印の無い写しは使わず、Release から落とし直す)

### 子の運用ルールの既定 (child-rules.md)

ハブの会話が子を立てる前に読むルール `%USERPROFILE%\.config\pjp\child-rules.md` の既定を、runner の手順 `child-rules` (order 60。`herdrHub` の
ホスト) が配る。何を比べてどう決めるか・衝突の解き方・既定の直し方は Linux と同じ
([`nix/README.md`「子の運用ルールの既定 (child-rules.md)」](../nix/README.md#子の運用ルールの既定-child-rulesmd))。

```powershell
dotfiles check --steps child-rules            # 配った版から変わったかを見る (何も書かない)
dotfiles apply --steps child-rules            # 配る
dotfiles apply --steps child-rules --force    # 既定を取り込む (PC の側は退避する)
pjp child rules sync --accept-local           # PC の側を残す・手でマージした後に、今の既定を反映済みにする (衝突のときに出たコマンドをそのまま打つ)
```

- 判定も書くのも `%LOCALAPPDATA%\dotfiles\bin\pjp-child.exe` (手順 `pjp-tools` が置く)。runner は clone のファイルを渡して打つので、
  exe の Release がまだ無くても、前の exe が `rules sync` を知っていれば新しい既定が配られる
- ほかの手順と違い、PC の側だけを変えたファイルは衝突にしない (書き換えて使うファイルなので)。ただし `--force` はそれも既定に戻す。
  ほかの手順の衝突を解くときは `--steps` で絞る
- `pjp-child.exe` が無い・前の版なら、ほかの手順は止めずに ⚠ で知らせる

### pjp mq の手元設定 (mq.toml)

`pjp mq` の手元設定 `%USERPROFILE%\.config\pjp\mq.toml` (`XDG_CONFIG_HOME` があればその下) と、この PC だけの値 `mq.host.toml` (同じディレクトリ) の配布と、release 専用ワーカーの既定起動ディレクトリ `%USERPROFILE%\.local\state\pjp\mq\worker` (`XDG_STATE_HOME` が絶対パスならその下、相対パス・空なら既定へフォールバック) の事前作成を、runner の手順 `mq-config` (order 60。全ホスト) が行う。
`[[defaults]]` の書き方と安全弁は Linux と同じ ([`nix/README.md`「PR の merge と release を 1 本ずつ進める (pjp mq)」](../nix/README.md#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq))。

```powershell
dotfiles check --steps mq-config            # 配った版・専用ディレクトリの状態を見る (何も書かない)
dotfiles apply --steps mq-config            # 配る + 専用ディレクトリを作る
dotfiles apply --steps mq-config --force    # 正本または既定テンプレートを取り込む (PC の側は退避する)
```

- `dotfiles-private` の clone に `pjp/mq.toml` があるホストでは、それを正本として配る。前に配った未編集の既定テンプレートがあれば自動で切り替え、PC の側に手書きの変更があれば衝突 (`⚠`) として diff と解決方法を出す (`--force` は `mq.toml.dotfiles-bak-<日時>` に退避して上書き)
- `dotfiles-private` にアクセスできないホストでは、clone の既定テンプレート (`nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml`) を初期配置する。置いた後にそのホスト向けに手で書き換えたファイルは衝突にせずそのまま残し (`--force` は退避して既定テンプレートに戻す)、未編集のままテンプレートだけ更新されたときは追従する
- release 専用ワーカーの CLI・アカウント・強さをこの PC だけ変えるなら、ホストの値の `[mq.worker]` に `cli` と、要れば `account` と `level` (か `model` と `effort` の両方) を書く ([ホストの値](#ホストの値))。`mq-config` が `mq.host.toml` に書き、
  `pjp mq` は共通の `mq.toml` より先に読む。`[mq.worker]` を消すと、次の `apply` で配ったものだけを消す。手で書いたもの・配った後に変えたものは衝突 (`⚠`) として残し (`--force` は
  `mq.host.toml.dotfiles-bak-<日時>` に退避して上書き・消す)、`[mq.worker]` を書いたことの無い PC の手書きのファイルには触らない。どこにも CLI を書かなければ、ワーカーは
  使える CLI を順に探して起こす ([`nix/README.md`](../nix/README.md#pr-の-merge-と-release-を-1-本ずつ進める-pjp-mq))
- 専用ワーカーディレクトリ (`~/.local/state/pjp/mq/worker`) は `apply` で冪等に作成する (置き先や親パスに通常ファイル等の非ディレクトリがある場合は壊さず失敗にする)。初回起動時のプロジェクト信頼確認を省くため、同じ専用ディレクトリ 1 件のみを対象に 3 CLI (`agy-settings`・`codex-config`・`claude-mq-trust`) が事前 trust を追記する
- 配った記録 (`mq.toml`・`mq.host.toml` の SHA-256 と、`mq.toml` の `source` = `private` / `template`) は `%LOCALAPPDATA%\dotfiles\state\mq-config.deployed.json` に置く

### Semantic Versioning・2 層 Release・新規バイナリ配布の追加

dotfiles はリポジトリ直下の `VERSION` と `nix/lib/version.nix` で Semantic Versioning (`v1.0.0`〜) を管理している (`CHANGELOG.md` に変更履歴と移行手順を記録)。

- **2 層 Release**:
  - **第 1 段 (Pre-release)**: `win-runner-<key12>` / `pjp-tools-<key12>` / `agent-selector-<key12>` / `pjp-ghq-pull-<key12>`。main への push ごとに作成され、30 日より古いものは新しい方から 20 本を残して GC される。
  - **第 2 段 (公式 `v*` Release)**: `.github/workflows/release.yml` がタグ `v<VERSION>` (または `v<VERSION>-rc.N`) で作成する。`.github/release-artifacts.json` に登録された全バイナリを既存の `<tag_prefix><key12>` から再利用収集 (未公開時のみ `windows-latest` でビルド) し、`release-manifest.json` (+ `.sha256`) とまとめて永久保存する。
- **準備完了ポインタ (`dist/ready`)**:
  - `.github/workflows/dist-ready.yml` (`.github/scripts/dist-ready.sh`) が、`main` への push および各バイナリ公開 workflow (`win-runner-release`・`pjp-tools-release`・`agent-selector-release`・`pjp-ghq-pull-release`・`win-tofu-provider-release`) の完了時に `.github/release-artifacts.json` と `win/tofu/provider/release-key-paths.txt` を動的に読み、全バイナリの Release (published・非 draft・asset + `.sha256` 完備) が揃った最新 commit へ `dist/ready` ブランチを fast-forward 更新する (巻き戻し・force push は行わない。自動更新の gate は repo 変数 `DIST_READY_PUBLISH == 'true'`、初回作成・dry-run・復旧は `workflow_dispatch`)。
  - Windows の `dotfiles --self-update` と Linux / WSL / macOS の `~/dotfiles/setup --self-update` は既定で `origin/dist/ready` に追従し (`--main` で `origin/main` 先端を追従)、全 OS でバイナリ公開済みの同じ commit に揃える (経緯は dotfiles-private の ADR 188)。
- **PC 側の 2 段フォールバック**:
  - `win/powershell/Invoke-DotfilesRunner.ps1` (runner) と `win/runner/src/steps/release_bin.rs` (`pjp-tools`・`agent-selector`・`pjp-ghq-pull` 等) は、第 1 段 (`<tag_prefix><key12>`) が 404 等で取得できない場合、`<clone>/VERSION` を読んで第 2 段 (`v<VERSION>`) へフォールバックする。
  - 第 1 段での `.sha256` / `key` 不一致および第 2 段での `.sha256` 不一致は、改ざん・破損として `cargo` へ戻らずに拒否して停止する。一方、第 2 段 (`v<VERSION>`) で `.sha256` は正当だが名乗る `key` が `HEAD` と異なる場合は「第 1 段が未公開・CI ビルド中」としてキャッシュから不整合ファイルを消去し、自動モードで `cargo` があれば cargo フォールバック、無ければ CI 完了待ちの案内を出して停止する。
- **新しいバイナリ配布を増やす手順** (`agent-selector`・`pjp-ghq-pull` がこの形):
  1. ソースの置き場所を決める: Linux / Windows 両対応の道具は `nix/pkgs/<tool>/`、Windows 専用は `win/<tool>/` に置く (独立した OSS として配るものは別 repo に切り出す)。
  2. バイナリに tree hash (`git rev-parse HEAD:<tree_path>`) を環境変数で埋め込み、`--version` で `key=<40字>` を出力できるようにする (crate の外を `include_str!` しない)。
  3. 個別の Pre-release workflow (`.github/workflows/<tool>-release.yml`、公開には共通の `.github/scripts/bin-release-publish.sh --id <id>` を使う) を用意し、共通台帳 [`.github/release-artifacts.json`](../.github/release-artifacts.json) にエントリ (`id`・`tree_path`・`tag_prefix`・`asset`・`sha256`) を追加して `.github/workflows/release.yml` の未公開フォールバック build job および `.github/workflows/dist-ready.yml` の `workflow_run.workflows` に足す (`dist-ready.sh` 自体は `.github/release-artifacts.json` を動的に読むため修正不要)。
  4. Windows runner の手順は [`win/runner/src/steps/release_bin.rs`](runner/src/steps/release_bin.rs) の `ReleaseBinSpec` を定義して `release_bin::sync` を呼ぶだけで、キャッシュ管理・2 段フォールバック・検証・安全配置 (`replace_file`)・PATH 同期がそのまま使える。
- **ホスト定義の最小バージョン検査 (`[runner] min_version`)**:
  - `host.toml` の `[runner]` に `min_version = "1.0.0"` を書くと、runner は未知のトップレベルキーや `[tools]` の未知キー検査より **先に** `<clone>/VERSION` と比較する。
  - clone が要求版未満なら未知キーエラーではなく `dotfiles --self-update apply` の案内を出して終了コード 2 で止まる。

### ホストの値

runner は、ホストの値を次の順に引く (経緯は dotfiles-private の ADR 111 (`docs/adr/111_win_runner_without_gh_*`)):

1. `--host-file <path>` (渡したとき。ほかは見ない)
2. 手元の `%USERPROFILE%\.config\dotfiles\host.toml`。gh にログインできない PC (pollenjp の private な repo を取れない PC) のホストの値で、引数なしの
   bootstrap が雛形 `templates/host.minimum.toml` (設定グループ minimum だけの値) を写す。その PC にだけあり、repo には戻さない
3. dotfiles-private の `win/hosts/<Windows のユーザー名>@<PC の名前>.toml` (`<PC の名前>` は `hostname` を小文字にしたもの。example-host なら
   `alice@example-host.toml`)。登録したホスト (`-Private` で揃えた PC) のホストの値

- 2 と 3 の両方があれば、`check` は 2 の値で確かめて ⚠ (ホストの値が 2 つある) を出し、`apply` は止まる (どちらを使うか決まらないので)。使わない方を
  退ける (`--host-file` でどちらかを渡せば、その 1 つだけを読む)
- どちらも無ければ、`check` は ⚠ を出してグループ minimum の既定で確かめ、`apply` は止まる (行に 2 つの置き場を出す)
- 手元の `host.toml` を dotfiles-private の `win/hosts/` へ移す (登録する)・登録した値を直すのは、Windows の AI に配る skill
  `pjp-dotfiles-register-win-host` の手順 (下書きを人と確かめ、`dotfiles check --host-file <下書き>` で検査して dotfiles-private に PR を出し、
  merge の後に `dotfiles --self-update` で clone を進めてから手元の `host.toml` を退ける)。ホストの要約のページ (dotfiles-private の
  `docs/hosts/`) は Nix で作るので、Windows では作らず、dotfiles-private の PR の CI が出し直して commit を足す

ホストの値は WSL の Nix のホスト (`nix/hosts/<user>@<hostname>.nix`) に当たる。

```toml
group = "minimum"             # minimum (既定)・almost・all (nix/README.md の「設定グループ」)

[tools]                       # 道具の switch。書かなければグループの既定 (runner/groups.json。minimum では false)
windowsClaudeCode = true
windowsTypeClipboard = true
windowsGh = true              # Windows の gh の導入とログインを使う PC (社用アカウントだけを使う PC を含む。-Gh または -Private で bootstrap を流した PC)
pjpPrivateRepos = true        # pollenjp の private な repo (dotfiles-private・agent-skills-private) を使う PC (windowsGh = true が必須。-Private で bootstrap を流した PC)

[runner]
min_version = "1.0.0"         # このホストの値が求める dotfiles の版 (書かなければ問わない)。前の enable はやめた設定 (書いても効かず、消すように知らせるだけ)

[opReason]                    # op-reason の設定
sshRelayMode = "per-call"     # SSH の中継のモード: per-call (既定)・show-only (効くのは [tools] opReasonSshRelay = true のとき)
installMethod = "msi"         # 導入方式: msi (既定)・zip (Smart App Control で未署名 MSI が止められる環境向けのフォールバック)
powershellEntry = false       # MSI 導入時に PathPowerShellEntry (powershell-entry を PATH 先頭) を有効にするか: false (既定)・true

[linkPicker]                  # link-picker の入れ方 (効くのは [tools] windowsLinkPicker = true のとき)
installMethod = "msi"         # 入れ方: msi (既定。per-user の MSI)・zip (Windows Installer を使えない PC 向けの link-picker.exe install)
desktopShortcut = false       # MSI でデスクトップのショートカット (DesktopShortcut) も入れるか: false (既定)・true (msi のときだけ)
userPath = false              # MSI で置き場所をユーザーの PATH に足す (UserPath) か: false (既定)・true (msi のときだけ)

[pjpd]                        # pJPD の入れ方 (効くのは [tools] windowsPjpd = true のとき)
installMethod = "msi"         # 入れ方: msi (既定。per-user の MSI)・zip (Smart App Control で未署名 MSI が止められる環境向けのフォールバック)
jsonDispatcher = true         # .json ディスパッチャ (pjpd-open.exe / --json-dispatcher) も登録するか: true (既定)・false

[sshd]                        # sshd の値 (使うのは [tools] windowsSshd = true のホストだけ)
authorizedKeys = [            # 入れる公開鍵。authorized_keys の 1 行を 1 つの文字列で。書かなければ null (鍵を置かない)・[] は 0 本
  'from="100.64.0.1,fd7a:115c:a1e0::1" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI... herdr@phone',
]
allowUsers = ["alice"]        # AllowUsers に書くユーザー。書かなければ null (Install-Sshd を流したユーザー)・[] は誰も入れない
allowFrom = ["100.64.0.0/10", "fd7a:115c:a1e0::/48", "127.0.0.1", "::1"]   # 入ってよい送り元。書かなければ null (tailnet と localhost)・[] はどこからも入れない

[sshd.tailnetTcpPorts]        # tailnet から開ける TCP のポート = そのポートに届いてよい送り元 (使うのは [tools] windowsSshd = true のホストだけ)
8443 = ["100.64.0.10", "fd7a:115c:a1e0::10"]   # tailnet の中のアドレスか CIDR を 1 つ以上。書かなければ開けない (tailnet からは 22 番だけ)

[t3Code]                      # T3 Code の Claude の手当て (効くのは [tools] windowsT3Code = true のとき)
clearClaudeEntrypoint = true  # CLAUDE_CODE_ENTRYPOINT="" を渡す (既定 false。クレジットを使う間だけ)

[tailscale]                   # Tailscale の無人運転 (効くのは [tools] windowsTailscale = true のとき)
unattended = true             # 無人運転のポリシー (HKLM の UnattendedMode) を always にするか (既定 true。false を明示すると dotfiles が書いた値を外す)

[power]                       # 電源とスクリーンセーバー (効くのは [tools] windowsPower = true のとき。電源につないだときの値で、分。0 はしない)
monitorOffMinutes = 120       # 画面を消すまで (書かなければ 120)
sleepMinutes = 300            # スリープするまで (書かなければ 300)
hibernateMinutes = 0          # 休止状態にするまで (書かなければ 0 = しない)
screenSaver = false           # false はスクリーンセーバーをなしにする (既定)。true は dotfiles が触らない

[wsl]                         # WSL に入れる distro (効くのは [tools] windowsWsl = true のとき)
distribution = "Ubuntu-24.04" # wsl --install --distribution に渡す名前 (書かなければ Ubuntu-24.04)
name = "u24"                  # 登録する名前 (wsl --install --name。書かなければ u24)

[ccPages]                     # cc-pages の待ち受けの port (Nix の dotfiles.ccPages.port と同じ名前と形)
port = 7778                   # 1〜65535 (書かなければ null で、cc-pages の既定の 7777)。status line の 📄top と footer の規則も同じ値

[herdr]                       # hc の core の起こし方 (true を書けるのは [tools] windowsHerdr が on のホストだけ)
coreAtLogon = true            # ログオンのときに hc の core を普段の権限で起こすか: false (既定)・true
denySshCoreStart = true       # SSH の会話からは hc の core を起こせないようにするか: false (既定)・true

[mq.worker]                   # pjp mq が自動で起こす release 専用ワーカーの、この PC だけの値 (Nix の dotfiles.mq.worker と同じ名前と形。書かなければ共通の mq.toml に従う)
cli = "claude"                # claude・agy・codex (書くなら要る)
account = "work"              # claude で起こすときのアカウント (claude-work。default は素の claude)。書かなければ共通の設定に従い、そこにも無ければ素の claude
level = "L2"                  # 性能レベル L1〜L4 (書かなければ共通の設定の level、無ければ L2)。model と effort は対応表 (pjp agent level) から引く
# model = "claude-opus-5-6"   # level の代わりに直に書くなら、model と effort を 2 つとも ("default" なら CLI の既定のモデル)
# effort = "high"             # low・medium・high・xhigh・max

[notion]                      # Notion へ書く skill の宛先 (Nix の dotfiles.notion と同じ名前と形。旧 [claude.notion] も後方互換エイリアスとして受理)
profile = "personal"          # このマシンの既定のプロファイル (書かなければ null)
routes = { "pollenjp/some-repo" = "work" }   # このマシンだけの宛先の規則 (書かなければ空)

[notion.override.personal]                   # プロファイルの値を、このマシンだけ差し替える (書かなければ空)
scanData = "https://app.notion.com/p/…"

[notion.tokens.personal]                     # このマシンで Notion の API キーを使うプロファイルと種類 (Nix の dotfiles.notion.tokens と同じ名前と形。書かなければ空)
kind = "personal"                            # integration (integration の API キー)・personal (個人用アクセストークン)
item = "op://<vault の ID>/<項目の ID>/<欄の ID>"   # 元の値の 1Password の参照 (欄まで。値ではない)。書かなければ null

[claude.tokens.alt]                          # この PC のアカウント alt に置いた claude setup-token の token (Nix の dotfiles.claude.tokens と同じ名前と形。書かなければ空)
label = "alt"                                # token の呼び名 (同じ token を置いたホスト・アカウントで同じにする)。書かなければアカウントの名前
item = "op://<vault の ID>/<項目の ID>/<欄の ID>"   # 元の token の 1Password の参照 (欄まで。値ではない)。書かなければ null

[agents]
prAssignee = "alice"                         # PR 作成時の既定 Assignee ("@me" か GitHub ユーザー名。書かなければ null で既定 "@me")
gitViaGh = true                              # git-via-gh.json の enable (pjp-ghq-pull・PowerShell fetch 系略語の既定。書かなければ tools.windowsGh に従う)

[github.tokens."github.com"]                 # この PC で使う GitHub の token (PAT) の置き場の宣言 (ドットを含むホスト名は引用符で囲む。書かなければ空)
account = "bot-user"                         # GitHub ユーザー名 (必須)
label = "bot-user"                           # token の呼び名 (書かなければ account を小文字化した値)
item = "op://<vault の ID>/<項目の ID>/<欄の ID>"   # 元の token の 1Password の参照 (欄まで。値ではない)。書かなければ null
```

- 書けるのは `group`・`[tools]`・`[runner] min_version`・`[opReason]` (`sshRelayMode`・`installMethod`・`powershellEntry`)・`[linkPicker]` (`installMethod`・`desktopShortcut`・`userPath`)・`[pjpd]` (`installMethod`・`jsonDispatcher`)・`[sshd]` (`authorizedKeys`・`allowUsers`・`allowFrom`・`tailnetTcpPorts`)・`[t3Code] clearClaudeEntrypoint`・`[tailscale] unattended`・`[power]` (`monitorOffMinutes`・`sleepMinutes`・`hibernateMinutes`・`screenSaver`)・`[wsl]` (`distribution`・`name`)・`[ccPages] port`・`[herdr]` (`coreAtLogon`・`denySshCoreStart`)・`[mq.worker]` (`cli`・`account`・`level`・`model`・`effort`)・`[notion]` (`profile`・`routes`・`override`・`tokens`。旧 `[claude.notion]` も後方互換エイリアスとして受理するが両方同時指定はエラー)・`[claude.tokens]` (`label`・`item`)・`[agents]` (`prAssignee`・`gitViaGh`)・`[github.tokens]` (`account`・`label`・`item`) だけ。道具の名前は `group.json` の `tools` と同じ
  (runner が使うのは `windowsClaudeCode`・`windowsClaudeAccounts`・`windowsClaudeDesktop`・`windowsHerdr`・`windowsNtn`・`windowsGlab`・`windowsAwsCli`・`windowsGcloud`・`windowsMupdf`・`windowsCodex`・`windowsAgy`・`windowsTypeClipboard`・`windowsAskReason`・`windowsLinkPicker`・`windowsPjpd`・`windowsOpenssh`・`windowsTailscale`・`windowsSshd`・`windowsCcPages`・`windowsT3Code`・`windowsThorium`・`windowsOrca`・`windowsChrome`・`windowsOnePassword`・`privateSkills` (旧 `claudePrivateSkills` も後方互換エイリアスとして受理)・`herdrHub`・`devTracker`・`gitIdentity`・winget のアプリの `windowsEverything`・`windowsSevenZip`・`windowsNotionApp`・`windowsDiscord`・`windowsObsStudio`・`windowsSlack`・`windowsFirefox`・`windowsGoogleDrive`・`windowsGeminiDesktop`・`windowsScreenToGif`・`windowsVoicemeeter`・`windowsRufus`・`windowsTreeSize`・`windowsLine`・Windows の設定の `windowsPower`・`windowsGoogleImeOnly`・`windowsUtf8Locale`・`windowsOneDriveRemoval`・`windowsWsl`・`windowsPrivacy`・画面自動操作の `windowsCuaDriver` と、
  `op-reason` の on/off の `onePassword`、SSH の中継の `opReasonSshRelay`、runner だけが読む `pjpPrivateRepos`・`windowsGh`。旧 `[tools] windowsVsCode` はやめた設定で、書いてあっても止めずに消すよう案内するだけ)。知らないキー・名前・`sshRelayMode` / `installMethod` / `powershellEntry` の知らない値・`[linkPicker]` の知らない値 (zip で `desktopShortcut`・`userPath` を true にしたものも)・`[pjpd]` の知らない値・`authorizedKeys` の読めない値・
  `allowUsers`・`allowFrom` の書けない値・`[sshd.tailnetTcpPorts]` の書けないポートと送り元・`[mq.worker]` の書けない値と組 (`cli` が無い・アカウントの名前の形でない `account`・`level` と `model` か `effort`・`model` と `effort` の片方だけ) は runner が止める (終了コード 2)
- 道具の既定は設定グループで決まる (dotfiles-private の ADR 109)。グループは道具の集合で、`minimum` (既定) では runner が使う道具は全部 false、
  `almost` では `all` だけの道具 (`windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval`) だけ false で残りは全部 true、`all` では全部 true。ほとんどのホストは `group = "minimum"` にして、使う道具を `[tools]` に 1 つずつ `true` で書く (何に頼っているかが TOML で分かる)。`all` だけの道具を入れずに他の全部を入れたい PC は `group = "almost"` を選ぶ。
  前のグループ (`personal`・`company`・`client`) は、書き直すよう案内して runner が止める (終了コード 2)。前と同じにする行は、`personal` なら
  `windowsClaudeCode`・`windowsHerdr`・`windowsNtn`・`windowsClaudeAccounts`・`windowsClaudeDesktop`・`privateSkills`・`herdrHub`・`gitIdentity`、
  `company` なら `windowsClaudeCode`・`windowsHerdr` と、足していた道具 ([`nix/README.md` の「前のグループから移す」](../nix/README.md#前のグループから移す))
- `windowsClaudeAccounts` (claude-personal・claude-work) は初回の apply で UAC の確認が出る手順 ([後述](#claude-personalclaude-work))。
  `windowsClaudeDesktop` (Claude Desktop。グループ `all` のみ既定で on、`almost`・`minimum` では off) も入れるときに UAC の確認が出る ([後述](#claude-desktop))
- `pjpPrivateRepos` (pollenjp の private な repo: `dotfiles-private`・`agent-skills-private` を使う PC か) と `windowsGh` (Windows の GitHub CLI (`gh`) の導入とログインを使う PC か。社用アカウントだけを使う PC を含む) は、Nix の option を持たない runner だけの道具
  (`nix/lib/groups.nix` の `runnerOnlyTools`)。どちらも minimum に入らず、all に入る。
  - `pjpPrivateRepos` が on の PC は `windowsGh = true` も必須で、bootstrap を `-Private` で流す (runner の手順 `bootstrap` も `-Check -Private` を流す)。off の PC では、pollenjp の private な repo を読む手順 (`ssh-config`・`port-forward`) と、ssh の設定と一緒に置く github.com の known_hosts (`ssh-known-hosts`) を流さず (↷)、`google-ime` は非公開の辞書を扱わない (設定を置き、公開の辞書の語は Windows の辞書に無ければ足すだけにする)。off にしても、前に置いたファイル (`.ssh\config.d` の写し・`hosts.json`) は消さない
  - `windowsGh` が on で `pjpPrivateRepos` が off の PC は、bootstrap を `-Gh` で流す (runner の手順 `bootstrap` も `-Check -Gh` を流す)。`pin-updates` は任意のアカウントの gh ログインだけで動くため `windowsGh` で on/off する
- 道具どうしの要る・要らないは `nix/lib/groups.nix` の表 (`runnerRequires` / `runnerRequiresAny` / `runnerOnlyTools`。runner には `groups.json` の `requires` / `requiresAny` で渡る) で決まる。on の道具の要る道具が
  off なら、runner がどれがなぜ要るかと直し方を出して止める (終了コード 2)。今の組:
  - `pjpPrivateRepos` は `windowsGh` が要る (pollenjp の private な repo を gh の資格情報で clone・更新する)。グループ all で `windowsGh = false` を書くなら `pjpPrivateRepos = false` (およびそれに頼る道具) も書く
  - `privateSkills` は `pjpPrivateRepos` と、`windowsClaudeCode`・`windowsAgy`・`windowsCodex` のいずれか 1 つ以上が要る (`agent-skills-private` の clone を読む)。`opReasonSshRelay` は `pjpPrivateRepos` が要る (中継のファイルを置く手順 `ssh-config` が
    dotfiles-private の `ssh/` を読む)。グループ all で `pjpPrivateRepos = false` を書くなら、2 つの `false` も書く
  - `herdrHub` (集約ハブ) は `windowsHerdr` と、`windowsClaudeCode`・`windowsAgy`・`windowsCodex` のいずれか 1 つ以上が要る (mod
    pjp-spaces と hc を入れる herdr-app と、ハブの会話のエージェント・土台の skill 配布手順)。`pjpPrivateRepos`・`windowsGh` は要らない (ハブと子の道具・mod・土台の skill は公開の dotfiles にある。
    [claude-skills と Windows のハブ](#claude-skills-と-windows-のハブ-w0-2))。minimum のホストなら `[tools]` に `herdrHub`・`windowsHerdr` と使うエージェントを書く
  - `devTracker` は `privateSkills` が要る (Dev Tracker の skill と `pjp ticket` を持つ `agent-skills-private`)
  - `windowsAgy` は `windowsChrome` が要る (Antigravity (`agy`) の `/browser` がローカルの Google Chrome (v144+) へ接続する。`npx` を提供する Node.js は手順 `mise-tools` で全グループに常時入る)。minimum のホストで `windowsAgy = true` にするときは `windowsChrome = true` も書く (minimum では既定で off。
    書かなければ、runner は自動で on にせず、上のとおり止まる)
- `privateSkills` (`agent-skills-private` の clone を Windows のエージェントで使うか) を書くと、手順 `local-env`・`pjp-tools`・`pjp` が on になり、各エージェント (`windowsClaudeCode`・`windowsAgy`・`windowsCodex`) との組み合わせで `claude-skills`・`agy-skills`・`codex-skills` が on になる。public な agent-skills の skill を配る `claude-agent-skills`・`agy-agent-skills`・`codex-agent-skills` は `privateSkills` によらず、各エージェントの道具だけで on になる ([後述](#公開の-skill-置き場-agent-skills))
- `devTracker` を書くと、各エージェントの共通指示 (`CLAUDE.md` / `AGENTS.md`) に Dev Tracker の「タスク管理」節が入り、`pjp-dev-tracker` が有効になる (`devTracker` が off で `windowsCcPages` が on のホストでは、代わりに `INSTRUCTIONS.cc-pages-tracker.md` が連結され `pjp-cc-pages-tracker` が有効になる。[後述](#claude-code-の設定))
- `onePassword` を書かなければ `op-reason` の行は off になり、runner は Windows の op-reason を確かめも入れもしない ([後述](#op-reason))
- `onePassword` の値で、skill と CLAUDE.md・AGENTS.md の条件ブロック `<!-- @host: onePassword -->` を出し分ける。off のホストには、skill
  `pjp-secrets` と共通指示の「シークレット」を、「値をファイルに平文で書かない」を努力義務にした短い文で配る。`privateSkills`・`devTracker` の値も
  同じく `<!-- @host: privateSkills -->`・`<!-- @host: devTracker -->` を出し分ける (書き方は `nix/files/claude/skills/README.md` の「3 エージェント向けの
  条件分岐と対象指定」)
- `opReasonSshRelay` (op-reason の SSH の中継) を使うホストは、`[tools]` に `opReasonSshRelay = true` を
  書き (1Password の `onePassword = true` も要る)、WSL の Nix の値にも `dotfiles.opReason.sshRelay.enable = true` を書く。モードは
  `[opReason] sshRelayMode` (書かなければ per-call。WSL の `dotfiles.opReason.sshRelay.mode` と同じ値にする)。書かなければ、runner は中継の task と
  `IdentityAgent` のファイルを置かない (前に置いたものは消す。[後述](#ssh-の中継))
- `windowsAskReason` (ask-reason。WSL の `dotfiles.askReason.enable` に当たる) は、all で on、minimum では off。on のホストでだけ、手順
  `ask-reason` が ask-reason を入れ、hook の手順 (`claude-hook`・`codex-hooks`・`agy-hooks`) が ask-reason の hook を登録する (置き場所の
  `ask-reason.exe` が起きるときだけ)。off にすると dotfiles が置いた hook を外す (ask-reason は消さない)。WSL で使うなら、WSL の Nix の値の `dotfiles.askReason.enable`
  も on にする ([後述](#ask-reason))
- `windowsLinkPicker` (link-picker。Windows にしか無い) は、all で on、minimum では off。on のホストでだけ、手順 `link-picker` が link-picker を
  入れて揃える (off にしても消さない)。入れ方と MSI の任意の部品は `[linkPicker]` で選ぶ: `installMethod` (`msi` (既定)・`zip`。zip は Windows Installer を
  使えない PC 向けの `link-picker.exe install`)、`desktopShortcut`・`userPath` (どちらも既定 false。true は msi のときだけ。zip で true にすると
  runner が止める)。既定のブラウザは runner では替えない (人が選ぶ。[後述](#link-picker))
- `windowsPjpd` (pJPD 構成図エディタ。Windows にしか無い) は、グループ `almost`・`all` では既定で on、`minimum` では off。on のホストでだけ、手順
  `pjpd` が pJPD を入れて揃える (off にしても消さない)。導入方式と `.json` ディスパッチャの登録は `[pjpd]` で選ぶ: `installMethod` (`msi` (既定)・`zip`。
  zip は Smart App Control 等で未署名 MSI が止められる環境向け)、`jsonDispatcher` (`true` (既定)・`false`。`true` で `.json` 自動判別ディスパッチャも登録。[後述](#pjpd))
- `windowsCcPages` (cc-pages。Linux の `dotfiles.ccPages.enable` に当たる) は、all で on、minimum では off (Linux と同じ)。minimum のホストで使うなら
  `[tools]` に `windowsCcPages = true` を書く (書かなければ `cc-pages` の行は off)。待ち受けの port は `[ccPages] port` (Linux の
  `dotfiles.ccPages.port`。1〜65535 の整数。書かなければ null で cc-pages の既定の 7777。0 と範囲の外・数でない値・知らないキーは runner が止める)。
  port は `windowsCcPages` によらず、status line の 📄top (`claude-statusline`・`agy-settings`) と footer の cc-page の規則 (`claude-footer-links`) にも
  入る (Linux と同じ)。7777 がほかと重なる PC (WSL の cc-pages を wslrelay が Windows の localhost に出している、など) だけ書く ([cc-pages](#cc-pages))
- `[herdr]` は hc の core の起こし方。`coreAtLogon` はログオンのときに core を起こすか
  ([ログオンのときに hc の core を起こす](#ログオンのときに-hc-の-core-を起こす))、`denySshCoreStart` は SSH の会話からは core を
  起こせないようにするか ([SSH からは hc の core を起こせないようにする](#ssh-からは-hc-の-core-を起こせないようにする))。別々に書け、どのグループでも
  既定は false で、書いたホストでだけ効く (道具の switch にすると、all・almost の PC で勝手に on になる)。`true` は `windowsHerdr` が on の
  ホストでだけ書け、off なら runner がわけを出して止める。`true`・`false` でない値と知らないキーも止める
- `windowsOpenssh`・`windowsTailscale`・`windowsSshd`・`windowsTypeClipboard` を書かなければ、`openssh`・`tailscale`・`sshd`・`type-clipboard` の行は off
  ([OpenSSH](#openssh)・[Tailscale](#tailscale)・[sshd](#sshd)・[type-clipboard](#type-clipboard))。`openssh` が off なら Windows に初めからある OpenSSH の
  まま使う (固定した版に入れ替えない)
- `[tailscale] unattended` は、Tailscale を無人運転 (Run unattended) にするかの設定 (書かなければ true の opt-out 方式)。効くのは `windowsTailscale` が on のときで、手順 `tailscale-unattended` が `HKLM\SOFTWARE\Policies\Tailscale` の
  `UnattendedMode` を `always` にする (UAC の確認が出る)。無人運転にしたくないホストだけ `unattended = false` を明示すると、dotfiles が書いた値だけを外す。`true`・`false` でない値と知らないキーは
  runner が止める ([Tailscale の無人運転](#tailscale-の無人運転))
- `[sshd] authorizedKeys` は sshd に入れる公開鍵 ([鍵の置き方](#鍵の置き方))。runner の手順 `sshd` が Windows の `%LOCALAPPDATA%\dotfiles\sshd\authorized_keys` に写しを置く。書かなければ null で、写しを
  置かない (前の写しは消す)。`[]` は鍵 0 本 (誰も入れない)。1 つの文字列が authorized_keys の 1 行 (前に `from="…"` を付けてよい) で、改行を含む値・
  authorized_keys の行として読めない値 (鍵の種類と base64 が無い・`#` で始まる) は runner が止める。実機の鍵と `from=` の IP は dotfiles-private にだけ書く
- `[sshd] allowUsers`・`allowFrom` は、sshd_config の `AllowUsers` に書くユーザーと、入ってよい送り元 (`Match Address` で絞る相手のアドレス)
  ([ユーザーと送り元](#ユーザーと送り元))。runner の手順 `sshd` が Windows の
  `%LOCALAPPDATA%\dotfiles\sshd\allow.json` に写しを置き、`Install-Sshd` がそれを読む。書かなければ null で既定 (`Install-Sshd` を流したユーザー・
  tailnet と localhost)、`[]` は誰も・どこからも入れない。どちらも書かなければ写しを置かない (前の写しは消す)。`allowUsers` は英小文字・数字・`. _ -` の
  名前、`allowFrom` は IPv4・IPv6 のアドレスか CIDR (範囲の頭のアドレスで書く) だけで、ほかは runner が止める。実機のユーザー名と端末の IP は dotfiles-private にだけ書く
- `[sshd.tailnetTcpPorts]` は、tailnet から開ける TCP のポートと、ポートごとに届いてよい送り元 ([tailnet から開けるポート](#tailnet-から開けるポート))。
  runner の手順 `sshd` が Windows の `%LOCALAPPDATA%\dotfiles\sshd\tailnet-tcp-ports.json` に写しを置き、`Install-Sshd` がそれを読んで拒否の規則に写す。
  書かなければ (空の表も) 写しを置かず (前の写しは消す)、拒否の規則は開けるポートを持つ前と同じ。ポートは頭に 0 を付けない 10 進の 1〜65535 で 22 でない
  もの、送り元は tailnet (`100.64.0.0/10`・`fd7a:115c:a1e0::/48`) の中のアドレスか CIDR (範囲の頭のアドレスで書く) を 1 つ以上で、ほかは runner が止める。
  実機のポートと端末の IP は dotfiles-private にだけ書く
- `windowsCodex` は、Codex CLI を入れるホストが `[tools]` に `windowsCodex = true` を書く (書かなければ `codex` の行は off。UAC の確認は出ない。GitHub の release の package を入れる。[後述](#codex-cli))
- `windowsT3Code` は、T3 Code を入れるホストが `[tools]` に `windowsT3Code = true` を書く (書かなければ `t3-code`・`t3-code-settings`・`t3-hub` の行は off。`t3-hub` は `herdrHub` も要る。[後述](#t3-code))。Claude に
  `CLAUDE_CODE_ENTRYPOINT=""` を渡すかは `[t3Code] clearClaudeEntrypoint` (書かなければ false で、`t3-code-settings` が settings.json からその要素を外す)
- `windowsThorium` は、Thorium Reader を入れるホストが `[tools]` に `windowsThorium = true` を書く (書かなければ `thorium` の行は off。user スコープで UAC の確認は出ない。[後述](#thorium-reader))
- `windowsOrca` は、Orca を入れるホストが `[tools]` に `windowsOrca = true` を書く (all では既定で on、minimum では書かなければ `orca`・`orca-agent-models`・`orca-cli-path`・`orca-settings`・`orca-update-delay`・`orca-hub` の行は off。`orca-hub` は `herdrHub` も要る。per-user の installer で UAC の確認は出ない。[後述](#orca))
- `windowsGlab` は、GitLab CLI (`glab`) を入れるホストが `[tools]` に `windowsGlab = true` を書く (almost・all では既定で on、minimum では書かなければ `glab` の行は off。user スコープの Inno Setup で UAC の確認は出ず、版のずれも揃える。[後述](#gitlab-cli-glab))
- `windowsAwsCli` は、AWS CLI (`aws`) を入れるホストが `[tools]` に `windowsAwsCli = true` を書く (almost・all では既定で on、minimum では書かなければ `aws-cli` の行は off。user スコープの WiX MSI で UAC の確認は出ず、版のずれも揃える。[後述](#aws-cli))
- `windowsGcloud` は、Google Cloud CLI (`gcloud`) を入れるホストが `[tools]` に `windowsGcloud = true` を書く (almost・all では既定で on、minimum では書かなければ `gcloud` の行は off。GCS の bundled-python zip を固定 SHA-256 で展開し、UAC の確認は出ず、版のずれも揃える。[後述](#google-cloud-cli-gcloud))
- `windowsMupdf` は、MuPDF (`mutool`) を入れるホストが `[tools]` に `windowsMupdf = true` を書く (almost・all では既定で on、minimum では書かなければ `mupdf` の行は off。公式 Windows 配布 zip を固定 SHA-256 で展開し、UAC の確認は出ず、版のずれも揃える。[後述](#mupdf-mutool))
- `windowsChrome` は、Google Chrome を入れるホストが `[tools]` に `windowsChrome = true` を書く (all では on。書かなければ `chrome` の行は off。
  入れるときだけ UAC の確認が出るので、minimum には入れず、UAC の確認を通せない PC (会社の PC など) では書かない。`windowsAgy` を使うホストは要る。
  [後述](#google-chrome))
- `windowsOnePassword` は、1Password のデスクトップアプリを入れるホストが `[tools]` に `windowsOnePassword = true` を書く (all では on。書かなければ `1password` の行は off。MSIX はこのユーザーに入り、UAC の確認は出ない。
  1Password を使う設定の `onePassword` (op-reason・git の署名) とは別の switch で、アプリを入れるだけ。[後述](#1password))
- winget のアプリの switch (`windowsEverything`・`windowsSevenZip`・`windowsNotionApp`・`windowsDiscord`・`windowsObsStudio`・`windowsSlack`・`windowsFirefox`・`windowsGoogleDrive`・`windowsGeminiDesktop`・
  `windowsScreenToGif`・`windowsVoicemeeter`・`windowsRufus`・`windowsTreeSize`・`windowsLine`) は `almost`・`all` で on、`minimum` では off。minimum のホストで入れるアプリは `[tools]` に `true` で、all のホストで入れたくない
  アプリは `false` で書く。1Password CLI (`op`) は、別の switch を持たず `onePassword`
  (op-reason と同じ。WSL の op の wrapper が Windows の `op.exe` を起こす) で入れる ([後述](#winget-のアプリ))。`windowsDiscord` は、Discord の
  自動起動とシステムトレイへの最小化を off にする手順 `discord-settings` も on/off する ([後述](#discord-の自動起動とトレイ))。なお Visual Studio Code の本体導入・設定配布・拡張機能管理は runner の対象外で、OpenTofu の `win/tofu/modules/vscode/` 専用 ([後述](#opentofu))
- Windows の設定の switch (`windowsPower`・`windowsGoogleImeOnly`・`windowsUtf8Locale`・`windowsPrivacy`) は `almost`・`all` で on、`minimum` では off (`windowsOneDriveRemoval` のみグループ `all` だけで既定 on、`almost`・`minimum` では off。いずれも新しい PC の手順の手作業を移したもの)。`windowsUtf8Locale` は揃えるときに
  UAC の確認が出て、効くのは再起動の後 (runner は再起動しない)。`windowsPrivacy` は、PC 全体の値 (`privacy-machine`) を揃えるときに UAC の確認が出る。電源の値は `[power]` (書かなければ画面を消すのは 120 分後・スリープは
  300 分後・休止状態にしない・スクリーンセーバーなし。分は 0〜10080 の整数で、ほかの値・知らないキーは runner が止める)。[電源とスクリーンセーバー](#電源とスクリーンセーバー)・
  [Microsoft IME を外す](#microsoft-ime-を外す)・[UTF-8 の既定の文字コード](#utf-8-の既定の文字コード)・[OneDrive を外す](#onedrive-を外す)・
  [プライバシーの設定](#プライバシーの設定)
- `windowsWsl` も all で on、minimum では off。入れる distro は `[wsl]` (`distribution`・`name`。書かなければ `Ubuntu-24.04` を `u24` の名前で。どちらも
  英数字と `. _ -` だけの 1〜64 字で、ほかの字・知らないキーは runner が止める)。その名前の distro が無いときだけ入れるので、前から WSL を使っている PC は、
  使っている distro の名前を `name` に書けば何も足さない。WSL の機能を入れるときは UAC の確認が出て、効くのは再起動の後 ([WSL](#wsl))
- `windowsCuaDriver` (Cua Driver MCP による dotfiles 段 2 画面設定の自動操作。Windows にしか無い) は、グループ `all` のみ既定で on、`almost`・`minimum` では off。on のホストでは手順 `cua-driver` がバイナリと Capability Manifest (`%USERPROFILE%\.config\cua-driver\dotfiles-gui.yaml`) を揃え、3 AI の手順 (`claude-files`・`agy-files`・`codex-config`) が隔離配布の subagent / `enabled = false` MCP 設定と操作レシピ skill `pjp-dotfiles-gui-setup` を配る。off のホストではバイナリを入れず、以前配置した manifest と 3 AI の設定は安全に掃除する ([Cua Driver](#cua-driver))
- `[notion]` (旧 `[claude.notion]`) は `notion` の手順が `%USERPROFILE%\.local\state\dotfiles\notion.json` に書く (Linux の home-manager が書くのと同じ中身。残存する旧 `claude-notion.json` は apply 時に消す)。
  runner が確かめるのは Nix の option と同じ型だけ (`profile` は `[a-z0-9][a-z0-9_-]*`・`routes` は文字列の表・`override` は表。日時は書けない)。
  プロファイルの名前やキーの綴りは、agent-skills-private の pjp-notion-profile が使うときに確かめる。TOML に null は無いので、`override` で値を消す形
  (Nix の `null`) は書けない
- `[notion.tokens.<名前>]` (旧 `[claude.notion.tokens.<名前>]`。Notion の API キーの宣言) は `notion-tokens` の手順が `%USERPROFILE%\.local\state\dotfiles\notion-tokens.json` に
  書き、`~/.config/pjp/env` の行と ACL を確かめる。宣言の形は Nix の option と同じに runner が確かめ、`kind` と `item` に書いた字は止める文に出さない
  ([後述](#notion-の-api-キーの宣言-notiontokens))
- `[claude.tokens.<名前>]` (claude の setup-token の token の置き場の宣言) は `claude-tokens` の手順が
  `%USERPROFILE%\.local\state\dotfiles\claude-tokens.json` に書く (`claude-account audit` が読む。既定のアカウント `personal`・`work` の宣言は、その
  アカウントを token で起こすスイッチを兼ね、launcher・`claude-account` もこのファイルを読む)。宣言の形は Nix の option と同じに runner が確かめ、
  名前・`label`・`item` に書いた字は止める文に出さない。素の claude の `default` は書けない ([後述](#claude-の-token-の置き場の宣言-claudetokens))
- dotfiles-private は、runner を build した dotfiles の clone の隣を探し、無ければ bootstrap の置き場 (`%USERPROFILE%\ghq\github.com\pollenjp\dotfiles-private`)
  を探す (一時の場所の clone から流しても見つかる)。どこを読んだかは出力の頭の「ホストの値:」に出る
- ホストの値が無い・2 つあるときの振る舞いは、この節の頭の「引く順」のとおり。別のファイルを使うなら `--host-file <path>`
- ホストの値から作った図のページ (グループ・道具の on/off と、その値がホストの値とグループの既定のどちらで決まったか。グループの入れ子の領域と
  ホストの囲みの線の HTML 版) は dotfiles-private の `docs/hosts/win/<ユーザー>@<PC>.md` にある (Notion にも写る)。ホストの値を足す・直すときは、
  同じ PR で WSL の `nix/scripts/private-host.sh summaries --private <dotfiles-private の作業ツリー>` を流して出し直す
  ([`nix/README.md`「ホストの要約」](../nix/README.md#ホストの要約)・skill `pjp-dotfiles-register-host`)。図に出す道具は、上の runner が使う道具
  (`nix/lib/groups.nix` の `runnerTools`。runner に道具を足したら、そこにも足す)
- `runner/groups.json` は生成物 (version 4。グループごとの道具の既定と必須依存 `requires` / `requiresAny` で、Nix が `nix/lib/groups.nix` の表から作る。`all` は全部 true)。表を
  変えたら、dotfiles の root で `nix eval --raw ./nix#lib.windowsGroupsJson > win/runner/groups.json` で出し直す (古ければ
  CI の `lint` が落ちる)

### WSL の setup から移ったホスト

WSL の setup が Windows へ配る道 (Nix の `dotfiles.wsl.windowsFiles`) はやめた。Windows の手順は runner の `dotfiles apply` で揃える
(`dotfiles --self-update apply` で、clone を進めてから流す)。

- ホストの値の `[runner] enable` はやめた設定 (前は false で「WSL の setup が配り、runner は Windows にしか無い手順だけを流す」の印だった)。
  runner はいつも全部の手順を揃える。書いてあっても止めずに知らせるだけなので、`[runner]` から `enable` の行を消す (`[runner]` に
  `min_version` も無ければ、表ごと消してよい)

- Nix のホストの値 (`nix/hosts/<user>@<hostname>.nix`) に残った `wsl.windowsFiles.*` の行は消す (書いても何もせず、home-manager が消すよう警告を出す)。
  on にしていた Windows の道具は、Windows のホストの値の `[tools]` にだけ書く (`claudeCode` → `windowsClaudeCode`、`herdr` → `windowsHerdr`、
  `openssh` → `windowsOpenssh`、`tailscale` → `windowsTailscale`、`sshd` → `windowsSshd`、`typeClipboard` → `windowsTypeClipboard` など)。
  `sshd.authorizedKeys` は `[sshd] authorizedKeys` に移す
- 初めて apply するときは記録が無いので、中身が repo と同じファイル・値は「同じ」(記録だけ作る) になり、違う中身は「置いた記録が無く」の衝突になる
  ([衝突したら](#衝突したら)と同じ解き方。PowerShell では `Copy-Item` か `--force`、取り込むなら `dotfiles import <id>`)。前に WSL の setup が置いたものも
  同じ扱い (runner は WSL の記録 `~/.local/state/dotfiles/windows-*` を読まず、自分の記録を `%LOCALAPPDATA%\dotfiles\state\` に作る)。`powertoys` は
  Keyboard Manager に一度だけ読み直させる
- `powershell-profile` も、初めての apply は `$PROFILE` の読み込みの行を見て記録だけ作る (行は足さない)。前に Windows 側で消した 1 行は、runner に
  足した記録が無いので足し直す。消したままにするなら、頭に `#` を付けた同じ行を `$PROFILE` に置く (`.config\powershell\dotfiles.ps1` を含む行があれば足さない)
- 前に WSL の setup が置いた後で dotfiles-private の `ssh/` から消したファイルは、runner が消さない (WSL の記録だけが知っている。`config.d` に残ると
  ssh が読み続けるので、手で消す)
- WSL の無い Windows も同じ (Nix のホストの値は無い)

### runner の手順

| order | id | すること | on/off | runner |
| --- | --- | --- | --- | --- |
| 5 | `bootstrap` | `bootstrap/Install-Bootstrap.ps1 -Check` (確かめるだけ。揃えるのは人が bootstrap を流す。ただし、固定した版より古い Git for Windows・GitHub CLI は、apply で `-Upgrade` を流して上げる (道具ごとに UAC の確認が出る。使っているプロセスがあれば上げない。SSH の会話では上げない。[古い Git と gh を上げる (-Upgrade)](#古い-git-と-gh-を上げる--upgrade))。`pjpPrivateRepos` が on のホストは `-Check -Private` で gh とそのログイン・4 つの clone・Build Tools・rustup を確かめ、`pjpPrivateRepos` が off で `windowsGh` のみ on のホストは `-Check -Gh` で gh とそのログイン・public な dotfiles の clone と手元のホストの値を確かめる。両方 off なら gh を使わない既定の形を確かめる。dotfiles の clone が origin の既定の branch より古ければ、終了コード 0 でも `dotfiles --self-update` で進めるよう · で知らせる。[bootstrap](#bootstrap-新しい-windows-で最初に流す)) | いつも | 有る |
| 6 | `winget` | `Install-WinGet.ps1`: winget (アプリ インストーラー) が固定した版より古い・入っていなければ、GitHub の Release の msixbundle と依存を SHA-256 で確かめてから `Add-AppxPackage` でこのユーザーに入れる (UAC は出ない。下げない)。winget を使うほかの手順より先に流す。CPU (x64・arm64 だけ)・`curl.exe` が無いなど入れられなければ知らせるだけ ([winget](#winget)) | いつも | 有る |
| 49 | `ask-reason` | `Install-AskReason.ps1`: Windows の ask-reason (per-user の MSI。UAC は出ない) を、入っていなければ入れ、版・PATH の Feature のずれや MSI の登録の無い中身も揃える (ps1 は `-IfMissing` を持たない)。同じ版で揃っていれば何も打たない。動いている `ask-reason.exe` (開いている窓・hook の途中) があれば、ps1 が何も変えずに止まる。hook の手順 (50) より先に流す ([ask-reason](#ask-reason)) | `windowsAskReason` | 有る |
| 50 | `agy-browser` | `%LOCALAPPDATA%\Google\Chrome\User Data\Local State` の `devtools.remote_debugging.user-enabled` が `true` かを確認する (ファイルは一切書き換えず、check・dry-run・apply とも同じ)。無効・未設定・ファイル不在・読込失敗なら ⚠ と `[段 3: 人]` の ※ で、Google Chrome から `chrome://inspect/#remote-debugging` にアクセスしてリモートデバッグを ON にする手順を案内する ([後述](#antigravity-agy)) | `windowsAgy` | 有る |
| 50 | `agy-files` | dotfiles の `AGENTS.md` (冒頭を `win/agy/AGENTS.windows.md` に差し替え・3 択タスク管理節・24,000 bytes 上限検査)・公開 skill (`%USERPROFILE%\.gemini\config\skills\` へ実体展開。`skip-skills.txt`・`pjp-t3-hub`・`!devTracker` 時の `pjp-dev-tracker`・`!(!devTracker && windowsCcPages)` 時の `pjp-cc-pages-tracker` は除外)・`windowsCuaDriver = true` 時の隔離 subagent (`config\agents\pjp-gui-setup\agent.md`。off 時は掃除)・hook の口 (`config\hooks\dotfiles-agy.exe`)・git 環境変数ラッパー (`%LOCALAPPDATA%\dotfiles\bin\agy-git.exe` とユーザー PATH 追加) を置く ([後述](#antigravity-agy)) | `windowsAgy` | 有る |
| 50 | `agy-hooks` | `%USERPROFILE%\.gemini\config\hooks.json` の `dotfiles-*` トップレベルキー (guard と念押しをまとめた `dotfiles-hooks`・`dotfiles-compact-guard`・`dotfiles-child-watch`) を部分管理する (ユーザー定義キーと順は残し、変更時は退避。[後述](#antigravity-agy))。`windowsAskReason` のホストでは、キー `dotfiles-ask-reason` に ask-reason の hook も置く ([ask-reason の hook](#ask-reason-の-hook)) | `windowsAgy` | 有る |
| 50 | `agy-keybindings` | `%USERPROFILE%\.gemini\antigravity-cli\keybindings.json` の `prompt.submit_alternate` を `["ctrl+enter", "alt+m"]` で部分管理する (他キーと順は残し、変更時は退避。[後述](#antigravity-agy)) | `windowsAgy` | 有る |
| 50 | `agy-settings` | `%USERPROFILE%\.gemini\antigravity-cli\settings.json` の `statusLine` (`dotfiles-agy.exe agy-statusline`) と `trustedWorkspaces` (`pjp mq` 専用ワーカーディレクトリ 1 件の追記) を部分管理する (他キー・既存エントリと順は残し、変更時は退避。[後述](#antigravity-agy)) | `windowsAgy` | 有る |
| 50 | `agy-skills` | agent-skills-private (旧 claude-skills) の `skills/` を `%USERPROFILE%\.gemini\config\skills\` へ実体ビルド展開し (無効 skill 除外。話題ごとの skill は[一覧から外す](../nix/README.md#agy-antigravity-の一覧))、`rules/*.md` を Antigravity 形式 (`trigger: glob` + クォート付き `globs:` / `trigger: always_on`) へ変換して `%USERPROFILE%\.gemini\config\rules\` へ記録つき配置・削除分掃除する。clone の場所を `%USERPROFILE%\.local\state\dotfiles\agent-skills-private-dir` に書き、残存する旧 `*-skills-dir` を削除する ([後述](#antigravity-agy)) | `windowsAgy` と `privateSkills` | 有る |
| 50 | `claude-env` | Claude Code の `%USERPROFILE%\.claude\settings.json` の `env` に、Claude の git を無署名・GitHub は gh の資格情報 (HTTPS) で通す設定と、feedback の送信を止める印と、自動更新を止める印と、PowerShell の tool を有効にする印を足す ([後述](#claude-skills-と-windows-のハブ-w0-2)) | `windowsClaudeCode` | 有る |
| 50 | `claude-files` | dotfiles の `CLAUDE.md` (冒頭を Windows のものに)・skill・agent・command を `%USERPROFILE%\.claude\` へ置き (ディレクトリは junction、ファイルはコピー。ハブと子の土台の skill は `herdrHub` のホストにだけ置き、`windowsCuaDriver = true` のホストには `agents\pjp-gui-setup.md` を生成配置・off 時は掃除)、hook の口 (runner の exe の写し `hooks\dotfiles-claude.exe`) を写す ([後述](#claude-code-の設定)) | `windowsClaudeCode` | 有る |
| 50 | `claude-footer-links` | `settings.json` の `footerLinksRegexes` を `nix/files/claude/footer-links.json` にする | `windowsClaudeCode` | 有る |
| 50 | `claude-hook` | `settings.json` の `hooks` に、hook の口と `Stop` の `child-watch` (`pjp-hub.exe child-watch stop --agent claude`) を exec form で登録する。`windowsAskReason` のホストでは ask-reason の hook も置く ([ask-reason の hook](#ask-reason-の-hook)) | `windowsClaudeCode` | 有る |
| 50 | `claude-model-settings` | `settings.json` の `modelSettings` に `nix/files/claude/model-settings.json` の値 (auto-compact の窓を 1M に固定する `autoCompactWindow`) を書く ([後述](#claude-code-の設定)) | `windowsClaudeCode` | 有る |
| 50 | `claude-skills` | agent-skills-private (旧 claude-skills) の clone の `skills/`・`agents/`・`commands/`・`rules/` の中身を `%USERPROFILE%\.claude\` へ (ディレクトリは実体ビルド展開または junction、ファイルはコピー)。clone の場所を `%USERPROFILE%\.local\state\dotfiles\agent-skills-private-dir` に書き、残存する旧 `*-skills-dir` を削除する | `windowsClaudeCode` と `privateSkills` | 有る |
| 50 | `claude-statusline` | `settings.json` の `statusLine` を hook の口の status line へ向ける | `windowsClaudeCode` | 有る |
| 50 | `claude-t3` | T3 Code の会話だけの Claude の設定 (`claude-code/t3/` の `settings.json`・`CLAUDE.t3.md`) を `%USERPROFILE%\.claude\t3\` へ記録つきのコピーで置き (改行は LF にし、JSON は object かを確かめてから置く。置き先で変えたファイルは衝突として知らせ、`--force` で上書き。置くファイルから外したものは、置いたままなら消す。`t3` がリンクなら触らない)、T3 の Launch arguments の文を出す (この手順は T3 の設定を書かない。`windowsT3Code` のホストでは `t3-code-settings` が書く。[後述](#claude-code-の設定))。記録は `%LOCALAPPDATA%\dotfiles\state\claude-t3.deployed.json` | `windowsClaudeCode` | 有る |
| 50 | `git-config` | git の設定 (`%USERPROFILE%\.config\git\config`・`ignore`) を、WSL の home-manager と同じ `nix/home/modules/git.toml` から置く (署名と delta は除く。Windows だけ `core.sshCommand` に Windows の OpenSSH の `ssh.exe` を足す。apply では `openssh` (96) の後に、その `ssh.exe` が変わっていればもう一度流す。[後述](#git-の設定)) | いつも (名前とメールは `gitIdentity`) | 有る |
| 50 | `git-gh` | GitHub との通信だけを gh の資格情報 (HTTPS) に向けて git を呼ぶ `git-gh.exe` を `%LOCALAPPDATA%\dotfiles\bin\git-gh.exe` に置いてユーザーの PATH に足し、`%USERPROFILE%\.local\state\dotfiles\git-via-gh.json` を書く (`enable` は `[agents] gitViaGh`、未指定時は `windowsGh` に従う。[後述](#git-gh-gh-の資格情報で-github-へ通す)) | いつも | 有る |
| 50 | `local-env` | マシンローカルの環境変数のファイル `%USERPROFILE%\.config\pjp\env` を、無ければ作り、頭の「dotfiles が書く欄」を、つないだ skill の `pjp-env.txt` から書き直す (Linux の `bootstrap-local-env` と同じ印と書き直し方。欄の外の行と値には触れない。dotfiles の節は入れない。[後述](#マシンローカルの環境変数-configpjpenv)) | `privateSkills` | 有る |
| 50 | `notion` | ホストの値の `[notion]` (旧 `[claude.notion]`) から `%USERPROFILE%\.local\state\dotfiles\notion.json` を書き、残存する旧 `claude-notion.json` を削除する | `windowsClaudeCode`・`windowsAgy`・`windowsCodex`・`privateSkills` のいずれか | 有る |
| 50 | `one-password` | 廃止した控え `%USERPROFILE%\.local\state\dotfiles\one-password.json` (前の版のこの手順が書いた) が残っていれば、apply で消す (check と dry-run は消さない)。1Password の有無は、skill と CLAUDE.md・AGENTS.md を配る手順が `[tools] onePassword` で出し分ける | いつも | 有る |
| 50 | `pr-assignee` | ホストの値の `[agents] prAssignee` から `%USERPROFILE%\.local\state\dotfiles\pr-assignee.json` を書く (Linux の home-manager と同じ中身。未設定でも `{"assignee":null}`。check と dry-run は書かない。`claude-env`・`agy-git.exe`・`codex-git.exe` は設定時に `PJP_PR_ASSIGNEE` を渡し、`pr-assignee-nudge` hook と `pjp-gh-pr-create` skill が読む) | `windowsClaudeCode`・`windowsAgy`・`windowsCodex`・`privateSkills` のいずれか | 有る |
| 51 | `agy-agent-skills` | public な agent-skills の clone の `skills/` を `%USERPROFILE%\.gemini\config\skills\` へ実体ビルド展開する (無効 skill は `agy-skills` と同じく除く)。dotfiles・agent-skills-private と同じ名前の skill と mod を兼ねる skill は配らず ⚠ で知らせる。clone の場所を `%USERPROFILE%\.local\state\dotfiles\agent-skills-dir` に書く ([後述](#公開の-skill-置き場-agent-skills)) | `windowsAgy` | 有る |
| 51 | `claude-agent-skills` | 同じく `%USERPROFILE%\.claude\skills\` へ (claude 向け)。`claude-files`・`claude-skills` (50) の後なので、dotfiles か private から agent-skills へ移った skill は、同じ apply で入れ替わる ([後述](#公開の-skill-置き場-agent-skills)) | `windowsClaudeCode` | 有る |
| 51 | `codex-agent-skills` | 同じく `%USERPROFILE%\.codex\skills\` へ (codex 向け。無効 skill は `codex-skills` と同じく除く) ([後述](#公開の-skill-置き場-agent-skills)) | `windowsCodex` | 有る |
| 52 | `agy-superpowers` | superpowers の skill (版は `nix/pkgs/superpowers/release.json`) を `%USERPROFILE%\.gemini\config\skills\` へ中身を変えずに写す。写しが無ければ apply で tag の zip を落とし、SHA-256 と skill の名前を照らして `%LOCALAPPDATA%\dotfiles\superpowers\` に置く ([後述](#superpowers-の-skill-agycodex)) | `windowsAgy` | 有る |
| 52 | `codex-superpowers` | 同じく `%USERPROFILE%\.codex\skills\` へ ([後述](#superpowers-の-skill-agycodex)) | `windowsCodex` | 有る |
| 54 | `pjp-tools` | ハブと子の道具 (`pjp`・`pjp-hub`・`pjp-child`・`pjp-mark`・`pjp-pack`・`pjp-render`・`pjp-mq`・`pjp-agent`) の exe を、clone の HEAD の `nix/pkgs/pjp-tools` に合う key の Release から落とし (sha256 と `pjp.exe --version` の key を確かめ、`%LOCALAPPDATA%\dotfiles\pjp-tools\<key>\` に写しと印を置く)、`%LOCALAPPDATA%\dotfiles\bin\` に置いて (入口の `pjp.exe` は最後に) ユーザーの PATH に足す。Release が無く cargo があれば手元で作る。sha256・key が合わない Release・写しの `pjp.exe` を起こせないときは止まる (cargo に戻らない。[後述](#ハブと子の道具-pjp-tools)) | `herdrHub`・`privateSkills`・`windowsAgy`・`windowsClaudeCode`・`windowsCodex` のいずれか | 有る |
| 55 | `notion-tokens` | ホストの値の `[notion.tokens]` (旧 `[claude.notion.tokens]`) から `%USERPROFILE%\.local\state\dotfiles\notion-tokens.json` を書き、宣言したプロファイルごとに `~/.config/pjp/env` の変数の行と、env の ACL を値を出さずに確かめて知らせる (Linux の home-manager と `bootstrap-notion-tokens` を 1 つにしたもの。env と ACL は書き換えない。[後述](#notion-の-api-キーの宣言-notiontokens)) | `windowsClaudeCode`・`windowsAgy`・`windowsCodex`・`privateSkills` のいずれか | 有る |
| 55 | `pjp` | agent-skills-private (旧 claude-skills) の shim を (要れば) `cargo install` して `<CARGO_HOME>\bin\pjp-skills.exe` に置き、`pjp-skills --build` で道具を作る。前の手順が入れた `<CARGO_HOME>\bin\pjp.exe` (cargo の記録で pjp-shim のもの) は、公開の入口 `pjp` を覆うので外す。外すのは、公開の入口 (手順 `pjp-tools` が置く `pjp.exe` と `pjp-hub.exe`) が置かれていて、新しい shim を作れてから ([後述](#claude-skills-と-windows-のハブ-w0-2)) | `privateSkills` | 有る |
| 60 | `child-rules` | 子の運用ルールの既定 (`nix/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md`) を、手順 `pjp-tools` が置いた `pjp-child.exe rules sync` で `%USERPROFILE%\.config\pjp\child-rules.md` に配る。手で直していなければ既定で書き換え、PC の側だけが変わっていれば残し、両方が変わっていれば書かずに差分と取り込み方を出す (衝突)。`--force` は元を `child-rules.md.dotfiles-bak-<日時>` に退避して既定に戻す ([後述](#子の運用ルールの既定-child-rulesmd)) | `herdrHub` | 有る |
| 60 | `claude-mq-trust` | Claude Code の既存 `.claude.json` (`%USERPROFILE%\.claude.json` および既定・登録済み全アカウントの `%USERPROFILE%\.claude-<名前>\.claude.json` のうち既に存在する通常ファイルのみ) へ、`pjp mq` 専用ワーカーディレクトリ (`C:/Users/<user>/.local/state/pjp/mq/worker`) の `projects["<path>"].hasTrustDialogAccepted = true` を原子的置換 (並行書き込みリトライ 3 回) で事前追記する (他キー・大文字小文字違いの他プロジェクト・順序を保持。symlink・非ファイル・JSON 異常・競合超過時は壊さずスキップ。[後述](#claude-code-の設定)) | `windowsClaudeCode` | 有る |
| 60 | `claude-skill-overrides` | `settings.json` の `skillOverrides` (pjp-cc-pages-tracker・pjp-dev-tracker の on/off・pjp-t3-hub の off・pack の skill を名前だけ・同期された skill を隠す) を書く | `windowsClaudeCode` | 有る |
| 60 | `hc-hub` | ハブ `%USERPROFILE%\h` を、手順 `pjp-tools` が置いた公開の `%LOCALAPPDATA%\dotfiles\bin\pjp-hub.exe init` で作る (作り済みなら雛形との差だけ直す。claude-skills の shim は使わない。[後述](#claude-skills-と-windows-のハブ-w0-2)) | `herdrHub` | 有る |
| 60 | `mq-config` | `pjp mq` の手元設定を `%USERPROFILE%\.config\pjp\mq.toml` に配り、ホストの値の `[mq.worker]` があれば隣の `mq.host.toml` に書き、専用ワーカーディレクトリ (`%USERPROFILE%\.local\state\pjp\mq\worker`) を事前作成する。dotfiles-private に `pjp/mq.toml` があれば正本として配り (未編集の既定テンプレートからは自動で切り替え、手書き変更があれば衝突)、アクセスできないホストでは既定テンプレート (`nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml`) を初期配置して PC 側の手書き変更を残す。`--force` は元を `mq.toml.dotfiles-bak-<日時>` に退避して上書き。記録は `%LOCALAPPDATA%\dotfiles\state\mq-config.deployed.json` ([後述](#pjp-mq-の手元設定-mqtoml)) | いつも | 有る |
| 87 | `opentofu` | `Install-OpenTofu.ps1`: ホスト別 `main.tf` があるマシン (または `--steps opentofu`) で OpenTofu (`tofu.exe` v1.13.12) を SHA-256 検証付きで `%LOCALAPPDATA%\Programs\opentofu` に揃えてユーザー PATH に足す。未移行ホストでは待機 (`·`) ([OpenTofu](#opentofu)) | いつも (main.tf 未配置時は待機) | 有る |
| 88 | `tofu-provider` | 自前 Go Provider (`win/tofu/provider`、`terraform-provider-windotfiles`) をソースハッシュ比較のうえ `%LOCALAPPDATA%\dotfiles\tofu\mirror\` へ純 Go (`CGO_ENABLED=0`) ビルド・配置する (`DOTFILES_TOFU_PROVIDER_BIN` で事前ビルド済み exe も可)。未移行ホストでは待機 (`·`) ([OpenTofu](#opentofu)) | いつも (main.tf 未配置時は待機) | 有る |
| 89 | `tofu` | ホスト別 `main.tf` をローカル配線 (`%LOCALAPPDATA%\dotfiles\tofu\` の `tofurc`・`TF_DATA_DIR`・`terraform.tfstate`) で `tofu init` / `plan` / `show -json` / `apply` する。純粋な削除予定 (`actions == ["delete"]`) があるときは撤去前提ガード (`DestroyGuard`。例: `link-picker` 削除時の既定ブラウザ検査) を実行し、前提未解除なら `--force` を含めて `⚠` (`[段 2: 画面]`) で安全停止する。3-way 衝突 (`[DOTFILES_CONFLICT_3WAY]`) 時は `⚠` で diff と解決 3 択を案内する。`pilot_steps` で移管済みの旧手順は自動スキップ (`·`) し二重管理を防ぐ ([OpenTofu](#opentofu)) | いつも (main.tf 未配置時は待機) | 有る |
| 90 | `files` | `manifest.toml` のファイルを配る ([配る](#配る)と同じ判定。記録は `%LOCALAPPDATA%\dotfiles\state\windows-files.deployed.json`)。runner の clone の `core.autocrlf` が true なら ⚠ (テキストが CRLF で取り出され、前に置いた LF のファイルと合わずに衝突になる。bootstrap の clone は false) | いつも | 有る |
| 90 | `op-reason` | `Install-OpReason.ps1 -SshRelay <モード\|off>` (非既定時のみ `-Method zip`・`-PowerShellEntry` を付与): Windows の op-reason (既定は Per-User MSI インストーラー、SAC 向け zip フォールバックあり) を、入っていなければ入れ、既存 zip からの自動移行や版・Feature のずれも揃える (ps1 は `-IfMissing` を持たない)。`-SshRelay` は `-Check` にも揃える流れにも渡し、ホストの値の `opReasonSshRelay` が on なら `[opReason] sshRelayMode` のモード (op-reason の CLI で op-reason 自身の task と中継を揃える。0.6.0 までの task `\pjp\op-reason-ssh-relay` は 1 回だけ消して移す)、off なら `off` (残った task を止めて消す。どちらの task も無ければ `op-reason.exe` を起こさない)。動いている `op-reason.exe` が中継だけなら、中継を止めて入れ替えて起こし直す (ほかの `op-reason.exe` が動いている・中継が窓を開いていれば、ps1 が何も変えずに止まる) ([op-reason](#op-reason)・[SSH の中継](#ssh-の中継)) | `onePassword` | 有る |
| 91 | `powertoys` | PowerToys を入れ (`Install-PowerToys.ps1 -IfMissing`)、Keyboard Manager と自動起動がオフならオンにして PowerToys を起動し直し、Keyboard Manager に `default.json` を読み直させる ([PowerToys](#powertoys) と同じ順と判定。check と dry-run は止めない・起こさない・イベントを送らない)。記録は `%LOCALAPPDATA%\dotfiles\state\powertoys-keyboard-manager.reloaded` | いつも | 有る |
| 91 | `ssh-config` | dotfiles-private の `ssh/*.ssh_config` を `%USERPROFILE%\.ssh\config.d\` へ写し、`config` (Include の 1 行) を置く ([ssh の設定](#ssh-の設定)と同じ判定。正本から消えたファイルは消す。`--force` は元を `<名前>.dotfiles-bak-<日時>` に退避して上書き・削除)。apply は書いた後に `ssh -v -G` で読むファイルも確かめる (check は、apply で書く・消すものが無いときだけ)。dotfiles-private の clone の `core.autocrlf` が true なら ⚠ (files と同じ)。記録は `%LOCALAPPDATA%\dotfiles\state\windows-ssh-config.deployed.json`。SSH の中継の switch (`opReasonSshRelay`) が on なら、中継が答えるのを見てから `config.d\00-op-reason-ssh-relay.ssh_config` (中継を指す `IdentityAgent`) も置く ([SSH の中継](#ssh-の中継)) | `pjpPrivateRepos` | 有る |
| 91 | `ssh-known-hosts` | clone の `openssh/github-known-hosts` (GitHub が公開しているホスト鍵。`github.com` と、443 番でつなぐときの `[ssh.github.com]:443` など) のうち、`%USERPROFILE%\.ssh\known_hosts` の同じ鍵の行が受け持っていないホストの行だけを末尾に足す (ほかの行は変えない)。GitHub が 2023 年に替えた前の RSA の鍵が残っていれば ⚠ で `ssh-keygen -R github.com` を案内する ([github.com の known_hosts](#githubcom-の-known_hosts)) | `pjpPrivateRepos` (`ssh-config` と同じ) | 有る |
| 92 | `fancyzones` | FancyZones の持つキー・カスタムレイアウト (uuid ごとに足す)・横向きの既定・ディスプレイへのあて方 (解像度の決まり・組の無い仮想デスクトップに組を作る) を書く ([FancyZones](#fancyzones) と同じ判定・PowerToys の形のバイト列。`--force` は直した・消したレイアウトと手であてた組も上書き。取り込みは worktree を切って `dotfiles import fancyzones <名前>… --into <worktree>` で写し、PR にする)。記録は `%LOCALAPPDATA%\dotfiles\state\windows-fancyzones.{applied,assigned}.json`、退避は `…\state\windows-fancyzones\backup\` (10 回分) | いつも | 有る |
| 94 | `starship-init` | `$PROFILE` (pwsh に聞く `CurrentUserCurrentHost`) に、starship を起こす 1 行 (`Get-Command starship` で囲む) を、`dotfiles.ps1` を読む行より前に足す (無ければ末尾に。新しい PC では、続く `powershell-profile` がその後ろに足す)。starship の init の行 (手で書いた行も) があれば何もせず、`dotfiles.ps1` を読む行より後ろにあれば前へ移すよう知らせる。足した後で消した 1 行は足し直さない (`--force` で足す)。差し込むときは前の中身を `%LOCALAPPDATA%\dotfiles\state\starship-init\backup\` へ写す。記録は `%LOCALAPPDATA%\dotfiles\state\starship-init.added.json` ([starship](#starship)) | いつも | 有る |
| 95 | `google-ime-install` | `Install-GoogleJapaneseInput.ps1`: 入っていなければ入れる (UAC)。ずれは知らせるだけ | いつも | 有る |
| 95 | `powershell-profile` | `$PROFILE` (pwsh に聞く `CurrentUserCurrentHost`) に `dotfiles.ps1` を読む 1 行を足す。読む行があれば何もせず、足した後で消した 1 行は足し直さない (`--force` で足す)。記録は `%LOCALAPPDATA%\dotfiles\state\windows-powershell-profile.json` ([PowerShell](#powershell)) | いつも | 有る |
| 96 | `openssh` | `Install-OpenSSH.ps1`: 入っていなければ入れる (UAC)。ずれは知らせるだけ。`onePassword` が off のホストは `-NoOnePassword` を付けて流し、1Password の SSH agent の案内を出さない ([OpenSSH](#openssh)) | `windowsOpenssh` | 有る |
| 96 | `sshd` | `Install-Sshd.ps1`: 入っていなければ OpenSSH の MSI に Server を足して揃える (UAC)。ずれは知らせるだけ。先にホストの値の `[sshd] authorizedKeys` から鍵の写しを、`allowUsers`・`allowFrom` からユーザーと送り元の写しを、`[sshd.tailnetTcpPorts]` から tailnet から開けるポートの写しを置く | `windowsSshd` | 有る |
| 96 | `tailscale` | `Install-Tailscale.ps1`: 入っていなければ入れる (UAC)。古いときは知らせるだけ (入っている版の方が新しければ揃っている扱い) | `windowsTailscale` | 有る |
| 97 | `1password` | `Install-1Password.ps1`: 入っていなければ MSIX を入れる (このユーザーに入る。UAC は出ない)。MSIX (Get-AppxPackage) か `1Password.exe` (旧来の exe・machine スコープの MSI) があれば何もしない。版は固定しない (1Password が自分で上げる。[1Password](#1password)) | `windowsOnePassword` | 有る |
| 97 | `7zip` | `Install-WingetApp.ps1 -Id 7zip.7zip`: 7-Zip が入っていなければ入れる (machine スコープ。UAC の確認が出る)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsSevenZip` | 有る |
| 97 | `agy` | `Install-Agy.ps1`: 入っていなければ入れる (UAC は出ない)。古いときは知らせるだけ (自己更新で固定版より新しければ揃っている扱い。[Antigravity (agy)](#antigravity-agy)) | `windowsAgy` | 有る |
| 97 | `chrome` | `Install-Chrome.ps1`: 入っていなければ入れる (machine スコープの MSI。UAC の確認が 1 回出る)。`chrome.exe` が Program Files か `%LOCALAPPDATA%` にあれば (winget 以外で入れたものも) 何もしない。版は固定しない (Chrome が自分で上げる。[Google Chrome](#google-chrome)) | `windowsChrome` | 有る |
| 97 | `claude-code` | `Install-ClaudeCode.ps1`: 入れる・揃える (clone の `nix/pkgs/claude-code/releases.json` を渡し、GitHub の release の zip を sha256・署名・版で確かめて `%LOCALAPPDATA%\Programs\claude-code` に入れ、そこをユーザーの PATH に足す。前に winget で入れた Claude Code があれば外す (昇格した会話では外さずに知らせる)。PATH のずれと、自動更新が止まっていないことは知らせるだけ。[Claude Code](#claude-code)) | `windowsClaudeCode` | 有る |
| 97 | `claude-desktop` | `Install-ClaudeDesktop.ps1`: 入っていなければ MSIX を入れる (昇格した Windows PowerShell の winget で。UAC の確認が 1 回出る)。古いときは知らせるだけ (入っている版の方が新しければ揃っている扱い)。旧来の exe の Claude が残っていれば、入れずに外し方を知らせ (UAC も出さない)、仮想マシン プラットフォームが off なら Cowork が使えないことを `·` で知らせる ([Claude Desktop](#claude-desktop)) | `windowsClaudeDesktop` | 有る |
| 97 | `codex` | `Install-Codex.ps1`: 入れる・揃える (clone の `nix/pkgs/codex/releases.json` を渡し、GitHub の release の package を sha256・署名・package の形・版で確かめて `%LOCALAPPDATA%\Programs\codex` に入れ、その `bin` をユーザーの PATH に足す。前に winget で入れた Codex CLI があれば外す (昇格した会話では外さずに知らせる)。PATH のずれは知らせるだけ。[Codex CLI](#codex-cli)) | `windowsCodex` | 有る |
| 97 | `cua-driver` | `windowsCuaDriver = true` のホストでは `Install-CuaDriver.ps1` で固定版のバイナリ 6 ファイルを `%LOCALAPPDATA%\Programs\cua-driver` に揃えてユーザー PATH に足し (UAC・常駐・AGPL 拡張なし)、Capability Manifest (`%USERPROFILE%\.config\cua-driver\dotfiles-gui.yaml`、UTF-8 BOM なし・LF) を実ユーザーパス展開済みで生成・記録つきコピー配置する (`%LOCALAPPDATA%\dotfiles\state\cua-driver.deployed.json`)。`windowsCuaDriver = false` のホストでは外部コマンドを打たず、以前この手順が配置した manifest があれば安全に削除する ([Cua Driver](#cua-driver)) | いつも (導入は `windowsCuaDriver`、off 時は manifest 掃除のみ) | 有る |
| 97 | `discord` | `Install-WingetApp.ps1 -Id Discord.Discord`: Discord が入っていなければ入れる (user スコープ。UAC は出ない)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsDiscord` | 有る |
| 97 | `everything` | `Install-WingetApp.ps1 -Id voidtools.Everything`: Everything が入っていなければ入れる (machine スコープ。UAC の確認が出る)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsEverything` | 有る |
| 97 | `firefox` | `Install-WingetApp.ps1 -Id Mozilla.Firefox.ja`: Firefox (日本語版) が入っていなければ入れる (machine スコープ。UAC の確認が出る)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsFirefox` | 有る |
| 97 | `fzf` | `Install-Fzf.ps1`: 入れる・揃える (winget の portable。PATH のずれは知らせるだけ。MSI の fzf が入っていれば入れずに、外し方を知らせる。[ghq・fzf](#ghqfzf)) | いつも | 有る |
| 97 | `gemini-desktop` | `Install-WingetApp.ps1 -Id Google.GeminiDesktop`: Gemini のデスクトップ版が入っていなければ入れる (user スコープ。UAC は出ない)。版は固定しない (Gemini が自分で上がる。[winget のアプリ](#winget-のアプリ)) | `windowsGeminiDesktop` | 有る |
| 97 | `ghq` | `Install-Ghq.ps1`: 入れる・揃える (PATH のずれは知らせるだけ。[ghq・fzf](#ghqfzf)) | いつも | 有る |
| 97 | `google-drive` | `Install-WingetApp.ps1 -Id Google.GoogleDrive`: Google Drive (パソコン版) が入っていなければ入れる (machine スコープ。UAC の確認が出る)。版は固定しない (Drive が自分で上がる。[winget のアプリ](#winget-のアプリ)) | `windowsGoogleDrive` | 有る |
| 97 | `herdr-app` | `Install-HerdrApp.ps1 -IfMissing`: 入れる・揃える (下げない。`-ReleasesFile` に clone の `nix/pkgs/herdr-core/releases.json`) | `windowsHerdr` | 有る |
| 97 | `line` | `Install-WingetApp.ps1 -Id XPFCC4CD725961 -Source msstore`: LINE のデスクトップ版が入っていなければ、Microsoft Store の source (msstore) から入れる (winget の source には無い。このユーザーに入り、UAC は出ない)。版は固定しない (LINE が自分で上がる。[LINE (Microsoft Store の source)](#line-microsoft-store-の-source)) | `windowsLine` | 有る |
| 97 | `link-picker` | `Install-LinkPicker.ps1` (ホストの値の `[linkPicker]` が既定でなければ `-Method zip`・`-DesktopShortcut`・`-UserPath` を付ける): Windows の link-picker (per-user の MSI。UAC は出ない。Windows Installer を使えない PC は zip の `link-picker.exe install`) を、入っていなければ入れ、版・部品のずれや MSI の登録の無い exe も揃える (ps1 は `-IfMissing` を持たない)。同じ版で exe と部品が揃っていれば何も打たない (同じ版の別の build の exe は、`/x` せずに MajorUpgrade で固定した build に上げる)。動いている `link-picker.exe` (選ぶ窓・設定の窓) があれば、ps1 が何も変えずに止まる。既定のブラウザは替えず、入っている exe の `--settings check` で登録と既定のブラウザを確かめ、違えば揃っている扱いのまま ⚠ (人が直す) で知らせる ([link-picker](#link-picker)) | `windowsLinkPicker` | 有る |
| 97 | `mise` | `Install-Mise.ps1`: 入れる・揃える (winget の portable。manifest の依存の VCRedist は入れない。PATH のずれは知らせるだけ。[mise](#mise)) | いつも | 有る |
| 97 | `nerd-font` | `Install-NerdFont.ps1`: MesloLGM Nerd Font が入っていなければ、固定した版の Nerd Fonts の `Meslo.zip` を落とし、zip と中の 4 つの SHA-256 を確かめてから、このユーザーの字体として入れる (`%LOCALAPPDATA%\Microsoft\Windows\Fonts` と HKCU の登録。UAC は出ない)。すべてのユーザーに入っていれば何もしない ([Nerd Font](#nerd-font)) | いつも | 有る |
| 97 | `notion-app` | `Install-WingetApp.ps1 -Id Notion.Notion`: Notion のデスクトップ版が入っていなければ入れる (user スコープ。UAC は出ない)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsNotionApp` | 有る |
| 97 | `ntn` | `Install-Ntn.ps1`: 入れる・揃える (PATH のずれは知らせるだけ) | `windowsNtn` | 有る |
| 97 | `obs-studio` | `Install-WingetApp.ps1 -Id OBSProject.OBSStudio`: OBS Studio が入っていなければ入れる (machine スコープ。UAC の確認が出る)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsObsStudio` | 有る |
| 97 | `op-cli` | `Install-WingetApp.ps1 -Id AgileBits.1Password.CLI -Command op`: 1Password CLI (`op`) が入っていなければ入れる (zip の portable で、このユーザーに入る。UAC は出ない。PATH で `op` が引ければ winget 以外で入れたものも入っているとみる)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `onePassword` | 有る |
| 97 | `pin-updates` | Windows に固定した版 (`Install-*.ps1`・bootstrap の 5 つ・herdr-app と herdr-core の `releases.json`・Codex CLI と Claude Code の `releases.json`) より新しく、出てから 7 日以上たった版 (見送っていないもの) が出ていないかを、Windows の gh (`gh api graphql` の 1 回の問い合わせ) で GitHub を読んで知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ)と同じ名前・判定・文。herdr-app・herdr-core の版ごとの Windows の成果物と出た日は `curl.exe` の HEAD で、Google Cloud CLI (gcloud) は GCS JSON API を `curl.exe` で見る)。7 日たった版は `·` (終了コードに数えない)、確かめられなければ ⚠。何も書かない (check・dry-run・apply は同じ) | `windowsGh` (gh のログインを使うホスト。中の名前ごとに `windowsNtn`・`windowsClaudeCode`・`windowsHerdr`・`windowsTailscale`・`windowsCodex`・`windowsAgy`・`windowsThorium`・`windowsOrca`・`windowsGlab`・`windowsAwsCli`・`windowsGcloud`・`windowsCuaDriver` と、Windows の ghq の dotfiles の clone (bootstrap の 5 つと ghq・fzf・starship・mise)) | 有る |
| 97 | `pjpd` | `Install-Pjpd.ps1` (ホストの値の `[pjpd]` が既定でなければ `-Method zip`・`-JsonDispatcher $false` を付ける): Windows の pJPD (per-user の MSI。UAC は出ない。SAC 等向けは zip 展開＋ショートカット＋`pjpd.exe register`) を、入っていなければ入れ、版・導入方式・`.json` ディスパッチャのずれや MSI 登録の無い既存中身も揃える。動いている `pjpd-app.exe` / `pjpd-open.exe` があれば、ps1 が何も変えずに止まる ([pJPD](#pjpd)) | `windowsPjpd` | 有る |
| 97 | `rufus` | `Install-WingetApp.ps1 -Id Rufus.Rufus -Command rufus -Shortcut Rufus`: Rufus が入っていなければ入れ、このユーザーのスタートメニューにショートカット `Rufus.lnk` を置く (portable の exe で、このユーザーに入る。UAC は入れるときには出ず、Rufus を起こすたびに出る。PATH で `rufus` が引ければ winget 以外で置いたものも入っているとみる。入っていてもショートカットが無い・指す先が違えば作り直す)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsRufus` | 有る |
| 97 | `screentogif` | `Install-WingetApp.ps1 -Id NickeManarin.ScreenToGif`: ScreenToGif が入っていなければ入れる (winget が machine スコープの MSI を選ぶと UAC の確認が出る)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsScreenToGif` | 有る |
| 97 | `slack` | `Install-WingetApp.ps1 -Id SlackTechnologies.Slack`: Slack が入っていなければ入れる (user スコープ。UAC は出ない)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsSlack` | 有る |
| 97 | `starship` | `Install-Starship.ps1`: 入れる・揃える (winget の portable。PATH のずれは知らせるだけ。MSI の starship が入っていれば入れずに、外し方を知らせる。[starship](#starship)) | いつも | 有る |
| 97 | `t3-code` | `Install-T3Code.ps1`: 入っていなければ入れる (user スコープ。UAC は出ない)。古いときは知らせるだけ (入っている版の方が新しければ揃っている扱い) | `windowsT3Code` | 有る |
| 97 | `thorium` | `Install-Thorium.ps1`: 入っていなければ入れる (user スコープ。UAC は出ない)。古いときは知らせるだけ (入っている版の方が新しければ揃っている扱い。[Thorium Reader](#thorium-reader)) | `windowsThorium` | 有る |
| 97 | `orca` | `Install-Orca.ps1`: 入っていなければ入れる (per-user。UAC は出ない)。古いときは知らせるだけ (入れた後は Orca が自分で上げる。入っている版の方が新しければ揃っている扱い。[Orca](#orca)) | `windowsOrca` | 有る |
| 97 | `glab` | `Install-Glab.ps1`: 入れる・揃える (user スコープの Inno Setup。UAC は出ない。machine スコープが入っていれば入れずに外し方を知らせる。[GitLab CLI (glab)](#gitlab-cli-glab)) | `windowsGlab` | 有る |
| 97 | `aws-cli` | `Install-AwsCli.ps1`: 入れる・揃える (user スコープの WiX MSI。UAC は出ない。machine スコープが入っていれば入れずに外し方を知らせる。[AWS CLI](#aws-cli)) | `windowsAwsCli` | 有る |
| 97 | `gcloud` | `Install-Gcloud.ps1`: 入れる・揃える (GCS の bundled-python zip を固定 SHA-256 で展開し、`bin` をユーザー PATH に追加。UAC は出ない。[Google Cloud CLI (gcloud)](#google-cloud-cli-gcloud)) | `windowsGcloud` | 有る |
| 97 | `mupdf` | `Install-MuPDF.ps1`: 入れる・揃える (公式 Windows 配布 zip を固定 SHA-256 で展開し、`%LOCALAPPDATA%\Programs\mupdf` をユーザー PATH に追加。UAC・常駐プロセスなし。[MuPDF (mutool)](#mupdf-mutool)) | `windowsMupdf` | 有る |
| 97 | `treesize` | `Install-WingetApp.ps1 -Id JAMSoftware.TreeSize.Free`: TreeSize Free が入っていなければ入れる (user スコープ。UAC は出ない)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsTreeSize` | 有る |
| 97 | `type-clipboard` | `Install-TypeClipboard.ps1`: 入っていなければ入れる。ずれは知らせるだけ | `windowsTypeClipboard` | 有る |
| 97 | `voicemeeter` | `Install-WingetApp.ps1 -Id VB-Audio.Voicemeeter.Banana`: Voicemeeter Banana が入っていなければ入れる (machine スコープ。UAC の確認が出る)。仮想の音声の機器を入れるので、入れた後に「再起動で効く」の ⚠ を出す (runner は再起動しない)。版は固定しない ([winget のアプリ](#winget-のアプリ)) | `windowsVoicemeeter` | 有る |
| 98 | `agy-hc-skill`・`agy-herdr-app-skill` | `hc --skill`・`herdr-app --skill` に頭を足して `%USERPROFILE%\.gemini\config\skills\{hc,herdr-app}\SKILL.md` を作る | `windowsAgy` と `windowsHerdr` | 有る |
| 98 | `discord-settings` | Discord の「起動時に自動で開く」と「システムトレイに最小化」を off にする。自動起動は `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` と `…\Explorer\StartupApproved\Run` の値 `Discord` を消し (あるものだけ。PowerShell の本文で。Discord が動いていても消す)、トレイは `%APPDATA%\discord\settings.json` の `MINIMIZE_TO_TRAY` を `false` にする (ほかのキーと順は残し、Discord と同じ 2 字下げの形で書く。無ければそのキーだけで作る。前の中身は `%LOCALAPPDATA%\dotfiles\state\discord-settings\backup\` へ)。Discord が動いていれば settings.json は書かずに知らせる (Discord を終えてから流し直す)。check と dry-run は読むだけ ([Discord の自動起動とトレイ](#discord-の自動起動とトレイ)) | `windowsDiscord` | 有る |
| 98 | `google-ime` | Google 日本語入力の設定 (`config1.db`) とユーザー辞書 (`user_dictionary.db`) を、`google-japanese-input/` と公開の辞書 (`google-japanese-input/dictionaries/`)・dotfiles-private の非公開の辞書のテキストから組み立てて置く ([Google 日本語入力](#google-日本語入力) と同じ判定・pjp-google-ime と同じバイト列と digest。protobuf は runner が手で読み書きする)。置いたら `taskkill /F` で変換サーバーを落とし、落とせなければ印を残して次の apply が落とし直す。apply は設定画面・辞書ツールが開いていれば置かない (`tasklist` で見る)。衝突は触らない (辞書は行の数だけ出す。語の diff は `--show-words`)。`--force` は退避して置き直す。取り込みは worktree を切って `dotfiles import google-ime --into <worktree>` で写し、PR にする (公開の側に同じ名前の TSV がある辞書は worktree へ、ほかの辞書は dotfiles-private の clone へ)。`pjpPrivateRepos` が off のホストは、公開の辞書の語を Windows の辞書に無ければ足すだけにする。check と dry-run は読むだけ (tasklist・taskkill も打たない)。記録と印と退避 (10 回分) は `%LOCALAPPDATA%\dotfiles\state\google-japanese-input\` | いつも (非公開の辞書は `pjpPrivateRepos`) | 有る |
| 98 | `hc-core-at-logon` | ホストの値の `[herdr] coreAtLogon = true` のホストで、ログオンのときに hc の core を普段の権限で起こす task `hc-core-at-logon-<SID>` を 1 つ置く (形が違えば置き直す)。書いていないホストでは、前にこの手順が置いた task だけを消す (説明に印の無い task には触らない)。core は起こさない・止めない。check と dry-run は task を読むだけ ([ログオンのときに hc の core を起こす](#ログオンのときに-hc-の-core-を起こす)) | いつも (置くのは `[herdr] coreAtLogon` のホストだけ) | 有る |
| 98 | `hc-core-deny-ssh-start` | ホストの値の `[herdr] denySshCoreStart = true` のホストで、hc の状態のフォルダに、SSH で入った会話 (NETWORK) からの書き込みを断る権限を 1 つ付け、SSH からは core を起こせないようにする (動いている core にはつながる)。書いていないホストでは、前にこの手順が付けた 1 つだけを外す (記録の無い権限には触らない)。core は起こさない・止めない。check と dry-run は権限を読むだけ ([SSH からは hc の core を起こせないようにする](#ssh-からは-hc-の-core-を起こせないようにする)) | いつも (付けるのは `[herdr] denySshCoreStart` のホストだけ) | 有る |
| 98 | `hc-skill`・`herdr-app-skill` | `hc --skill`・`herdr-app --skill` に頭を足して `%USERPROFILE%\.claude\skills\{hc,herdr-app}\SKILL.md` を作る | `windowsClaudeCode` と `windowsHerdr` | 有る |
| 98 | `herdr-app-mods` | `herdr-app/mods/<名前>/` を herdr-app の home の `mods\<名前>\` へ記録つきのコピーで置く (ハブの mod `pjp-spaces` は配らない。herdr-app が mod のフォルダに書くファイルと、home のほかの場所には触らない。[後述](#herdr-app-の-mod)) | `windowsHerdr` | 有る |
| 98 | `herdr-app-pjp-spaces` | dotfiles のハブの mod `herdr-app/mods/pjp-spaces/` を herdr-app の home の `mods\pjp-spaces\` へ記録つきのコピーで置き、同梱の layout `main` を写した `layouts\pjp-main.json` の spaces を pjp-spaces に替え、`pjp-sidebar-tabs` が置けていれば sidebar の Spaces と Agents をタブで切り替える stack にする (初めては `herdr-app do layout.clone` で写し、表示する layout が pjp-main に替わる。main が変わったら作り直す。[後述](#herdr-app-の印-pjp-spaces)) | `herdrHub` | 有る |
| 98 | `mise-shims-path` | mise の shims の置き場 (`%LOCALAPPDATA%\mise\shims`。環境変数 `MISE_DATA_DIR`・`XDG_DATA_HOME` があれば mise と同じくその下) を、ユーザーの PATH の頭 (最初の要素) に置く (無ければ頭に足し、ほかの所にあれば同じものを指す要素を全部抜いて頭へ移す。展開した絶対パスで、値の型と、ほかの要素の並びと `%VAR%` の書き方は変えない。`%VAR%` を展開して大文字小文字を見ずに比べる)。置き場がまだ無くても足す (mise が初めて道具を入れたときに作る)。足したら、新しく開く端末から効くことを ※ で出す。check と dry-run は読むだけ ([shims の置き場](#shims-の置き場)) | いつも | 有る |
| 98 | `mise-tools` | `mise/dotfiles-tools.toml` の `[tools]` の道具 (bottom・go・jq・node) を、固定した版で入れる。`mise where <道具>@<版>` で入っているかを見て、無ければ apply で `mise install <道具>@<版>` を打ち、読み直して確かめる (mise は `%USERPROFILE%` で起こす。PATH に無ければ winget の置き場の `mise.exe`)。版が全部の桁まで数字で書かれていなければ読まずに ⚠。mise のグローバルの設定の版が違う (`config.toml` が勝っている)・PATH で mise の shims 以外の実行ファイル (旧 winget 版の `C:\Program Files\nodejs\node.exe` 等) が優先されている・mise の `minimum_release_age` を過ぎた新しい版があるときは ※ で知らせる。check と dry-run は入れない ([mise で入れる道具](#mise-で入れる道具)) | いつも | 有る |
| 98 | `op-reason-skill`・`agy-op-reason-skill`・`codex-op-reason-skill` | 手順 `op-reason` が入れた `%LOCALAPPDATA%\Programs\op-reason\SKILL.md` (op-reason の手引き。`op-reason --skill` と同じ中身) を、Claude Code・agy・Codex の skill の置き場の `op-reason\SKILL.md` に置く。違えば書き直す (op-reason を上げると写し直る)。claude-<名前> のアカウントへは `claude-accounts` が写す ([op-reason の手引き (skill)](#op-reason-の手引き-skill)) | `onePassword` と、`windowsClaudeCode`・`windowsAgy`・`windowsCodex` | 有る |
| 98 | `orca-agent-models` | Orca の起動時デフォルトモデルと effort (TUI・Native Chat 共通の `agentLaunchChoices`) を、`agent-selector` (`nix/pkgs/agent-selector/src/choice.rs`) の既定 (`claude`・`antigravity`・`codex`) と同期する。Orca の profile の SQLite (`%APPDATA%\orca\profiles\<profile>\profile-state.db`) の settings の `agentLaunchChoices` を、`orca-update-delay` と共通の排他 (`%APPDATA%\orca\.profile-state-access` の `maintenance`)・二重チェック・バックアップ (`%LOCALAPPDATA%\dotfiles\state\orca-agent-models\backup\`) で、Orca が閉じているときだけ書く (権限設定・`defaultTuiAgent`・他エージェント・`fastMode` 等の他オプションはそのまま保持する)。Orca が動いていれば書かず、`[段 2: 画面]` の ※ で Orca を終えて流し直すよう出す。check と dry-run は読むだけ ([Orca の既定モデルと effort](#orca-の既定モデルと-effort)) | `windowsOrca` | 有る |
| 98 | `orca-cli-path` | Orca の CLI (`orca.exe`) の置き場 `%LOCALAPPDATA%\Programs\orca\resources\bin` を、ユーザーの PATH の末尾に足す (展開した絶対パスで、値の型と、ほかの要素の `%VAR%` の書き方は変えない。`%VAR%` を展開して大文字小文字を見ずに比べ、入っていれば何もしない。`orca.exe` が無ければ足さない)。足したら、新しく開く端末から効くことを ※ で出す。check と dry-run は読むだけ ([Orca の CLI を PATH に足す](#orca-の-cli-を-path-に足す)) | `windowsOrca` | 有る |
| 98 | `orca-hub` | Orca のハブ `%USERPROFILE%\o` を、手順 `pjp-tools` が置いた公開の `pjp-hub.exe init --dir %USERPROFILE%\o --flavor orca` で作り (作り済みなら雛形との差だけ直す。決め方は `hc-hub` と同じで、`pjp-hub.exe check` で差を見て、ほかの種類のハブなど init が止まる所では init を打たない)、Orca に登録する (2 行目。`orca repo list` に無ければ `orca repo add`。止まっている Orca は、登録を確かめた印が無いときだけ `orca open` で起こす。SSH の会話では起こさない。登録できなければ、Orca の画面で登録するよう `[段 2: 画面]` の ※ で出す。check と dry-run は `orca status`・`orca repo list` だけを打つ。[Orca のハブ](#orca-のハブ-o)) | `windowsOrca`・`herdrHub` | 有る |
| 98 | `orca-settings` | Orca の匿名の使用状況データの送信 (テレメトリ) を切るユーザー環境変数 `ORCA_TELEMETRY_DISABLED=1` と `DO_NOT_TRACK=1` を確かめて書く (`t3-code-settings` の環境変数と同じ手。別の値が入っていれば上書きする。`DO_NOT_TRACK` はほかの道具の送信も止めうる)。書いたら Orca を終えて (タスクトレイからも) 起こし直すよう ※ で出す。check と dry-run は読むだけ ([Orca のテレメトリ](#orca-のテレメトリ)) | `windowsOrca` | 有る |
| 98 | `orca-update-delay` | Orca の Settings → Updates の「Update delay」を dotfiles の版の猶予 (7 日。`pin-updates` の `GRACE_DAYS`) にする。Orca の profile の SQLite (`%APPDATA%\orca\profiles\<profile>\profile-state.db`) の settings の `updateDelayDays` を、Orca が閉じているときだけ、Orca の CLI と同じ排他 (`%APPDATA%\orca\.profile-state-access` の `maintenance`) を取ってから書く (書く前に db を `%LOCALAPPDATA%\dotfiles\state\orca-update-delay\backup\` に写す。値の字だけを替える)。Orca が動いていれば (participants の印と `orca status` で見る) 書かず、Orca を終えて流し直すよう `[段 2: 画面]` の ※ で出す。確かめた形と違えば書かず、画面で選ぶよう ※ で出す。前に落ちた runner の印は apply が片付ける。check と dry-run は読むだけ ([Orca の Update delay](#orca-の-update-delay)) | `windowsOrca` | 有る |
| 98 | `t3-code-settings` | T3 Code のテレメトリを切るユーザー環境変数 `T3CODE_TELEMETRY_ENABLED=false` と、`%USERPROFILE%\.t3\userdata\settings.json` の決めたキー (Claude の home・Launch arguments・新しいスレッドの既定・`CLAUDE_CODE_ENTRYPOINT`) を合わせる (ほかのキーと順は残す。Launch arguments は `claude-t3` の置き先に 2 つのファイルがそろっているときだけ書く。前の中身は `%LOCALAPPDATA%\dotfiles\state\t3-code-settings\backup\` へ。[後述](#t3-code)) | `windowsT3Code` | 有る |
| 98 | `t3-hub` | T3 Code のハブ `%USERPROFILE%\t3-hub` を、手順 `pjp-tools` が置いた公開の `pjp-hub.exe init --dir %USERPROFILE%\t3-hub --flavor t3` で作る (作り済みなら雛形との差だけ直す。決め方は `hc-hub` と同じで、`pjp-hub.exe check` で差を見て、ほかの種類のハブなど init が止まる所では init を打たない)。ハブが無かったときは、T3 Code の画面でハブをプロジェクトとして足すよう `[段 2: 画面]` の ※ で出す (runner は足さない。[T3 Code のハブ](#t3-code-のハブ-t3-hub)) | `windowsT3Code`・`herdrHub` | 有る |
| 98 | `tailscale-unattended` | `Set-TailscaleUnattended.ps1`: Tailscale の無人運転のポリシー (`HKLM\SOFTWARE\Policies\Tailscale` の `UnattendedMode`) を、ホストの値の `[tailscale] unattended` に揃える。書かない・true なら値が無いときだけ `always` を書き (System32 の Windows PowerShell を UAC で昇格させて書く。確認が 1 回出る。管理者の権限で動いていれば直に書き、管理者でない SSH の会話では揃えずに知らせる)、false なら dotfiles が書いた `always` だけを外す。dotfiles が書いていない値 (組織の管理・手で書いた値) は書き換えも外しもせずに知らせる。書いた・外した後は `tailscale syspolicy reload` で Tailscale に読み直させる (サービスは再起動しない)。書いた記録は `%LOCALAPPDATA%\dotfiles\state\tailscale-unattended.previous.json` ([Tailscale の無人運転](#tailscale-の無人運転)) | `windowsTailscale` | 有る |
| 99 | `agent-selector` | agent-selector (略語 `c`・`cs`・`a`・`x`、別名 `*-selector`。claude・agy・codex のコマンドと option を矢印キーで選んで起こす単一バイナリ) の exe を、clone の `nix/pkgs/agent-selector` に合う Release から落として (無く、cargo があれば作って) `%LOCALAPPDATA%\dotfiles\bin\agent-selector.exe` に置き、ユーザーの PATH に足す。旧 `claude-selector.exe` と旧控えも掃除する (check と dry-run は落とさず・cargo を打たない。[後述](#agent-selector-c--cs--a--x)) | `windowsClaudeCode` か `windowsAgy` か `windowsCodex` | 有る |
| 99 | `agy-skill-list` | 配り終えた `%USERPROFILE%\.gemini\config\skills\` の、agy の skill の一覧の大きさを数え、上限の 8 割を超えたら ⚠ で知らせる (何も書かない。apply では毎回流す。[agy の一覧](../nix/README.md#agy-antigravity-の一覧)) | `windowsAgy` | 有る |
| 99 | `alt-tab` | `Set-AltTab.ps1`: Alt+Tab に Microsoft Edge のタブを表示しない設定 (`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` の `MultiTaskingAltTabFilter` = `3`) に揃える (管理者の権限は要らない)。組織の管理 (グループ ポリシー `BrowserAltTabBlowout` / MDM) が別の値に決めているときは書かずに知らせる。書く前の値を残し、書き換えたときはエクスプローラーの再起動かサインアウトし直しを案内する ([Alt+Tab のタブ表示](#alttab-のタブ表示)) | いつも | 有る |
| 99 | `cc-pages` | cc-pages (cc-page のページを見せるローカルの web ビューア。自作の OSS) を入れて常駐させる: `win/pins.json` (`tools.cc-pages`) に固定した版の Release の zip (`cc-pages-windows-<amd64\|arm64>.zip`) を落とし、SHA-256 を固定した値と比べ、解いた exe の `--version` を確かめて `%LOCALAPPDATA%\dotfiles\bin\cc-pages.exe` に置き、ユーザーの PATH に足す。ホストの値の `[ccPages] port` を書いたホストは `%USERPROFILE%\.config\cc-pages\config.toml` に `addr` を書く。ログオンと 1 分ごとの task (`cc-pages-serve-<SID>`) で `conhost.exe --headless` から `cc-pages serve` を窓なしで起こし、`http://localhost:<port>` が答えるのを確かめる (exe・config.toml・task を替えたら serve を止めて起こし直す)。版を固定していない・Release が無い (404) ときは · で続ける (check と dry-run は落とさず・起こさない。[後述](#cc-pages)) | `windowsCcPages` | 有る |
| 99 | `claude-accounts` | claude-<名前> (既定の personal・work と `claude-account add` で足したもの) の `%USERPROFILE%\.claude-<名前>\` を用意し (settings.json と CLAUDE.md は `~/.claude` へのファイルの symlink。足りなければ UAC の確認が 1 回出る)、launcher の `claude-<名前>.exe` と管理のコマンドの `claude-account.exe` を `%LOCALAPPDATA%\dotfiles\bin` に置いてユーザーの PATH に足す ([後述](#claude-personalclaude-work)) | `windowsClaudeAccounts` と `windowsClaudeCode` | 有る |
| 99 | `claude-tokens` | ホストの値の `[claude.tokens]` から `%USERPROFILE%\.local\state\dotfiles\claude-tokens.json` を書く (Linux の home-manager と同じ中身。宣言が無くても `{"accounts":{}}`。check と dry-run は書かない。読むのは `claude-account audit` と、既定のアカウントを token にするかを決める launcher・`claude-account`。[後述](#claude-の-token-の置き場の宣言-claudetokens)) | `windowsClaudeAccounts` と `windowsClaudeCode` | 有る |
| 99 | `github-tokens` | ホストの値の `[github.tokens]` から `%USERPROFILE%\.local\state\dotfiles\github-tokens.json` を書く (Linux の home-manager と同じ中身。宣言が無くても `{"hosts":{}}`。check と dry-run は書かない。読むのは `pjp token-push` 等。[後述](#github-の-token-の置き場の宣言-githubtokens)) | いつも | 有る |
| 99 | `google-ime-only` | `Set-GoogleImeOnly.ps1`: 言語の一覧の日本語の入力方式を Google 日本語入力だけにする (Microsoft IME を外す。`Set-WinUserLanguageList` を Windows PowerShell で)。Google 日本語入力が入っていなければ外さずに知らせ、日本語が一覧に無ければ何もしない ([Microsoft IME を外す](#microsoft-ime-を外す)) | `windowsGoogleImeOnly` | 有る |
| 99 | `herdr-app-keys` | `herdr-app/keys.json` (dotfiles が持つキー) を herdr-app の home の `keys.json` に書き足す (ほかのキーと順は残し、dotfiles が書いた値でないキーは衝突として知らせる。`herdr-app/keys.defaults.json` に書いた herdr-app の既定の値は書き換える。keys.json が無ければ書かない。[後述](#herdr-app-のキー)) | `windowsHerdr` | 有る |
| 99 | `international` | `international/managed.json` の値だけを、日付と時刻の形式 (`HKCU\Control Panel\International`) へ書く ([日付と時刻の形式](#日付と時刻の形式) と同じ判定。PowerShell の本文を `pwsh` (PowerShell 7) に `-EncodedCommand` で渡し、SetLocaleInfoW で書いて WM_SETTINGCHANGE を送り、読み戻す。衝突は触らない。`--force` は衝突も書く。取り込みは worktree を切って `dotfiles import international --into <worktree>` で写し、PR にする。check と dry-run は読むだけ。SSH の会話の apply は書く値があれば書かずに ⚠)。記録は `%LOCALAPPDATA%\dotfiles\state\windows-international.applied.json` | いつも | 有る |
| 99 | `onedrive-removal` | `Remove-OneDrive.ps1`: このユーザーに OneDrive が入っていれば外す (`winget uninstall --id Microsoft.OneDrive`。管理者の権限は要らない)。アカウントをリンクしている・フォルダーをバックアップしている・リンクを読めない・PC 全体に入っている (外すとほかのユーザーにも効く) ときは外さずに知らせる ([OneDrive を外す](#onedrive-を外す)) | `windowsOneDriveRemoval` | 有る |
| 99 | `pjp-ghq-pull` | pjp-ghq-pull (ghq の repo を選び、既定 branch を fetch と fast-forward で最新にする TUI) の exe を、clone の `nix/pkgs/pjp-ghq-pull` に合う Release から落として (無く、cargo があれば作って) `%LOCALAPPDATA%\dotfiles\bin\pjp-ghq-pull.exe` に置き、ユーザーの PATH に足す (check と dry-run は落とさず・cargo を打たない。[後述](#pjp-ghq-pull-ghq-の-repo-をまとめて最新にする)) | いつも | 有る |
| 99 | `port-forward` | dotfiles-private の `ssh/port-forward.toml` を確かめて JSON にし、`%USERPROFILE%\.config\port-forward\hosts.json` に置く ([port forwarding (pf)](#port-forwarding-pf) と同じ確かめ・中身・判定。`--force` は元を `hosts.json.dotfiles-bak-<日時>` に退避して上書き)。記録は `%LOCALAPPDATA%\dotfiles\state\windows-port-forward.deployed.json` | `pjpPrivateRepos` | 有る |
| 99 | `power` | `Set-Power.ps1`: 電源 (今の電源プランの、電源につないだときの画面を消す・スリープ・休止状態までの時間) とスクリーンセーバーを、ホストの値の `[power]` に揃える (`powercfg /change` と HKCU。管理者の権限は要らない。グループ ポリシーで決まったスクリーンセーバーは書かずに知らせる。[電源とスクリーンセーバー](#電源とスクリーンセーバー)) | `windowsPower` | 有る |
| 99 | `privacy-machine` | `Set-Privacy.ps1 -Scope Machine`: PC 全体のプライバシーの設定 (位置情報サービス・デバイスの検索・診断データを必須だけに。HKLM) を共有しない側に揃える (System32 の Windows PowerShell を UAC で昇格させて書く。確認が 1 回出る。管理者の権限で動いていれば直に書き、管理者でない SSH の会話では揃えずに知らせる)。組織の管理 (グループ ポリシー・MDM) が共有する側に決めた値は書かずに知らせる。書く前の値を残す ([プライバシーの設定](#プライバシーの設定)) | `windowsPrivacy` | 有る |
| 99 | `privacy-user` | `Set-Privacy.ps1 -Scope User`: このユーザーのプライバシーの設定 (手書き入力とタイピングの改善・エクスペリエンスのカスタマイズ・広告 ID・オンライン音声認識。HKCU) を共有しない側に揃える (管理者の権限は要らない。[プライバシーの設定](#プライバシーの設定)) | `windowsPrivacy` | 有る |
| 99 | `terminal` | `windows-terminal/managed.json` のキーだけを Windows Terminal の `settings.json` へ書き足す (Windows Terminal の初期値 (`windows-terminal/initial.json`) は衝突にせず書き換える。[Windows Terminal](#windows-terminal) と同じ判定・`jq --indent 4` と同じバイト列。衝突は触らない。`--force` は退避して書く。取り込みは worktree を切って `dotfiles import terminal --into <worktree>` で写し、PR にする)。記録は `%LOCALAPPDATA%\dotfiles\state\windows-terminal.applied.json`、退避は `…\state\windows-terminal\backup\` (10 回分) | いつも | 有る |
| 99 | `utf8-locale` | `Set-Utf8Locale.ps1`: 既定の文字コード (HKLM の ACP・OEMCP・MACCP) を UTF-8 (65001) にする (System32 の Windows PowerShell を UAC で昇格させて書く。確認が 1 回出る)。効くのは再起動の後で、「再起動で効く」の ⚠ を出す (runner は再起動しない)。書く前の値を残す ([UTF-8 の既定の文字コード](#utf-8-の既定の文字コード)) | `windowsUtf8Locale` | 有る |
| 99 | `wsl` | `Install-Wsl.ps1`: WSL が入っていなければ、System32 の `wsl.exe` を UAC で昇格させて `wsl --install --no-distribution` を流す (確認が 1 回出る。効くのは再起動の後で、「再起動で効く」の ⚠ を出す。runner は再起動しない)。その名前の distro (ホストの値の `[wsl]`) が無ければ、昇格せずに `wsl --install --distribution <distro> --name <名前> --no-launch` で入れ、初めてのユーザーを作る手を出す ([WSL](#wsl)) | `windowsWsl` | 有る |

- ps1 は clone の中のものを、PATH の `pwsh` (無ければ Windows PowerShell) で `-Check` してから、`-IfMissing` か
  引数なしで流す (出力は UTF-8 にしてから流す)。ps1 の締めの行の文言 (「→ Install-Ntn で揃える」など) を変えるときは
  `runner/src/steps/ps1.rs` も直す
- 版を固定しない winget のアプリ (`7zip`・`discord`・`everything`・`firefox`・`gemini-desktop`・`google-drive`・`line`・`notion-app`・`obs-studio`・`op-cli`・`rufus`・`screentogif`・`slack`・`treesize`・`voicemeeter`)・字体
  (`nerd-font`)・Windows の設定 (`alt-tab`・`power`・`google-ime-only`・`utf8-locale`・`onedrive-removal`・`privacy-user`・`privacy-machine`)・WSL (`wsl`)・Tailscale の無人運転のポリシー (`tailscale-unattended`) は、Windows にしか無い手順で、1 つの約束 (`-Check` の終了コードが 0 揃っている・3 入っていない (`-IfMissing` で入れる)・
  1 差がある (締めの行が「→ <コマンド> で揃える」なら引数なしで揃える)・2 確かめられない) で流す。表は `runner/src/steps/ensure.rs` の `SPECS` で、
  ps1 (`Install-WingetApp.ps1`) にはアプリごとの `-Id`・`-Name` (と `-Source`・`-Command`・`-Shortcut`) を、`Set-Privacy.ps1` には `-Scope User`・`-Scope Machine` を、`Set-TailscaleUnattended.ps1` にはホストの値の `[tailscale] unattended` から `-Unattended always`・`unset` を渡す。出力に「再起動で効く」の行があれば ⚠ を足す (runner は再起動しない)。
  入れた・揃えた後にも ※ の行が残れば (揃えられないものが残った・サインインし直すなど)、その行を添えた ⚠ の行を足す
- 待つ上限は手順ごとに決める (`-Check` は 60〜120 秒、入れる・揃えるのは 300〜600 秒。Claude Code は 1800 秒 (約 340 MB を 2 回落とす)。Windows にしか
  無い Claude Desktop も 1800 秒 (約 300 MB の MSIX と、UAC の確認を押すまでの間))。
  時間切れなら pwsh を、その子孫 (pwsh が打った winget など) ごと `taskkill /T /F` で止める (残った winget が後の手順の winget と重ならない
  ように。UAC で昇格した子孫と、Windows Installer のサービスの側で動く msiexec は止められない)

### runner の手順を足す

1. `runner/src/steps/<名前>.rs` に trait `Step` を書く (id・order・題・on/off (`Gate`) と、
   `Mode` (check・dry-run・apply) ごとの中身)。外の
   コマンドは `ctx.sys` で打ち (試験で偽物に差し替えられる)、置き場所は `ctx` から引く (`ctx.repo_path(…)`・隣の clone の
   `ctx.sibling("claude-skills")` (隣に無ければ bootstrap の置き場)・`ctx.roots`・記録の置き場の `ctx.state_dir`)。記録が要れば `record::Records` (files と同じ形の JSON)。
   記録が版つき・入れ子 (`{"version":1,"files":{…}}`) なら `record::FileRecords`。置き先の中身と記録で書く・衝突を決めるコピー (files・ssh-config・
   port-forward の形) は `steps/deploy.rs` の判定 (`judge`。退避・消すことと `--force` の案内も) を使う。JSON を
   書くときは `runner/src/jv.rs` (数の字を保ち、jq と同じく比べて同じ形で書く) を使い、1 回ぶんの退避は `fsutil::backup_run_dir`
   (`<UTC の時刻>-<pid>` のディレクトリ) を使う。ユーザー環境変数を確かめて書くなら `steps/user_env.rs` の `env_row` を使う
2. `runner/src/steps/mod.rs` の `all()` に 1 行足す (order と id の順に並ぶ)。2 フェーズの `apply` のために、trait `Step` の `apply_decision`
   (Phase 1 の `check` の行から、Phase 2 の `apply` を飛ばしてよいか。`skip_if_no_action` など `steps/mod.rs` の決め方を使う) を必ず書き
   (書かない既定は毎回 `apply` で、試験 `every_step_spells_out_its_apply_decision` が止める)、前の手順が入れる・置くもので `check` の答えが
   変わるなら、その手順の id を `apply_after_steps` に挙げる (先の手順が変えたら、確かめ直す)。`apply` が書いたら必ず `check` と違う行を返す
   手順は、`apply_changed` で行が同じなら変えていないと言える (ps1・ensure・bootstrap。下流に確かめ直させない)。`steps/mod.rs` の試験
   `apply_decision_contracts_for_key_steps` に、その手順の行を足す
3. 偽の `Sys` (`testutil::FakeSys`) で分かれ道を試す (偽のコマンドの stderr の行は `testutil::stderr_line` で印を付ける。`stdout_only` の写しに入らず、
   流す口には届く本物の口と同じになる)。check と apply の Phase 1 は手順を並列に流すので `Sys` は `Send + Sync` で、偽物の答えの closure も
   `Send + Sync` にする (状態は `Arc<testutil::TrackedMutex<…>>`・atomic で持つ。`TrackedMutex` は、同じ thread がもう持っている錠を取り直すと
   std の `Mutex` のように止まらずに panic する。錠を持ったまま closure や callback を呼ばない)。打たれたコマンドは `calls()`、待った長さは
   `sleeps()` の写しで見る (並列に流した手順の間では、打った順は決まらない)
4. この節の表に行を足す

手順は order の順に流すので、前の手順が書く中身が、後ろの手順の入れるもので変わることがある (`git-config` (50) の `core.sshCommand` と、
OpenSSH を入れる `openssh` (96))。そのときは前の手順に trait `Step` の `rerun_after` を書く: apply で後ろの手順が流れた直後に runner が聞き、true なら
その場でもう一度流す (締めの表では、前の手順の行を「<後ろの手順> の後に流し直した: 」の行に置き換える。1 回目の出力は見出しの上に残る。check と
dry-run では聞かない)。書き直すものが無ければ false を返す (毎回流し直さない)。相手の手順の id と順は、前の手順の試験で確かめる (変わると黙って効かなくなる)

### runner を直すとき

- Windows の clone で runner を直して試すと、launcher は key を作るパス (`win/runner`・`nix/pkgs/pjp-tools/crates/pjp-render`・`nix/pkgs/pjp-tools/Cargo.toml`) に commit していない変更を見て、cargo で build して流す (cargo が要る。gh の無い
  PC は `Install-Bootstrap.ps1 -Rust`)。commit した後・push していない間も、その key の Release が無いので cargo で build する。いつも build するなら
  `$env:DOTFILES_RUNNER = 'cargo'` ([runner の exe (Release)](#runner-の-exe-release))
- runner の exe に `win/runner` の外のファイルを埋めない (`include_str!`・`include_bytes!`)。key は `win/runner` の tree だけで決まるので、外を埋めると、
  そのファイルを変えても古い中身の exe が選ばれる。外のファイルは動くときに clone から読む (`runner/tests/embeds.rs` が見る)
- C ランタイムは `runner/.cargo/config.toml` で静的にリンクする (MSVC の target だけ。環境変数 `RUSTFLAGS` を置くと無視される)。Release の exe の CI が
  `dumpbin /dependents` で確かめる
- `win/runner` で `cargo fmt`・`cargo clippy --all-targets -- -D warnings` と、直した所の `cargo test -- <試験の名前の一部>`。試験の全部は CI
  ([`.github/workflows/win-runner.yml`](../.github/workflows/win-runner.yml)) が Linux と `windows-latest` (MSVC) で流す
- WSL や Linux で build するには C のリンカ (`cc`) が要る。無ければ flake の nixpkgs の gcc を借りる:
  `nix shell --inputs-from ../../nix nixpkgs#gcc --command cargo test`
- toolchain は `runner/rust-toolchain.toml` (1.99.1。claude-skills と同じ)、crate は `toml`・`serde_json`・`sha2`・`winquote` と、trait だけを使う `serde`
  (serde_json と toml が引いている版。順を保つ JSON の型 `runner/src/ojson.rs` に使う)。版は公開から 7 日以上たったものにする (`Cargo.lock` の間接の
  依存も。cargo には猶予の設定が無いので、作り直したら crates.io の公開日時を見て、新しすぎる版は `cargo update -p <名前> --precise <前の版>` で
  下げる)。例外は `winquote` 0.1.0 と 0.1.1 (自分たちの crate で、ユーザーが認めてどちらも公開の日に入れた。次に上げる版からは決まりどおり。
  `runner/Cargo.toml` のコメント)。C のコンパイラが要る crate と HTTP の crate は足さない。serde_json の `preserve_order` は足さない (foldhash を
  引き、`Map` の並びを crate 全体で変える)
- `Cargo.lock` (runner と agent-selector と pjp-ghq-pull の) の版に届け出の済んだ脆弱性が無いかは、CI の `cargo-lock-vulns`
  ([`.github/workflows/cargo-lock-vulns.yml`](../.github/workflows/cargo-lock-vulns.yml)) が PR と毎朝照らす。落ちたときの直し方 (直した版へ上げる・
  理由と期限をつけて受け入れる) は [`nix/README.md`「Cargo.lock の既知の脆弱性 (osv-scanner)」](../nix/README.md#cargolock-の既知の脆弱性-osv-scanner)
- settings.json の env に足す git の組と名前 (Linux だけの `CLAUDE_CODE_SHELL` と Windows だけの `GCM_INTERACTIVE`・`CLAUDE_CODE_USE_POWERSHELL_TOOL` を除き、過不足なく同じ値) と notion.json の中身も、Linux の CI が `tests/claude_parity.rs` で、Linux の
  `nix/home/modules/claude.nix` / `nix/home/modules/agents.nix` が sandbox のホストに書く claude-env.json・notion.json (`nix eval`) と突き合わせる
- git の設定 (`git-config`) は、Linux の CI が `tests/git_parity.rs` で、Linux の home-manager の `programs.git` (sandbox と作り物のホスト。`nix eval`) と
  突き合わせる (Windows に入れない署名と delta の外に値の差が無いか・書き方が home-manager の toGitINI と同じか)。どの OS でも同じにする値は
  `nix/home/modules/git.toml` を直す (git.nix に直に書いた値は Windows に届かず、この突き合わせが落ちる)
- Rust に写した Claude Code の hook・status line (`src/hooks/`) と skillOverrides (`src/steps/claude_skill_overrides.rs`) は、Linux の CI が同じ入力で
  bash の版 (`nix/files/claude/hooks/*.sh`・`statusline-command.sh`・`nix/scripts/bootstrap-claude-skill-overrides.sh`) と突き合わせる
  (`DOTFILES_WIN_BASH_PARITY=1`。手元の Linux でも bash と jq があれば流れる)。コマンドを読む 4 つの guard は、bash の版の試験 (`nix/tests/<名前>.test.sh`)
  に exe の `claude-hook <名前>` を呼ぶ包みを渡して流し (`tests/guard_suites.rs`。public-vocab-guard は、引数のある呼び出しを検査の CLI の
  `public-vocab <引数>` に渡す)、lexer (`src/hooks/guard/lex.rs`) は awk と突き合わせる。hook の
  登録 (`src/steps/claude_hook.rs` の `REGISTRATIONS`) は、`bootstrap-claude-hook.sh` の `register` の行と入口 `bash-hooks.sh` の並びに突き合わせる
  (Linux に bash の版の無い ref-review-gate・op-guard を除く。agy・Codex の表は `agy-hooks.sh`・`codex-hooks.sh` に)。さらに 3 エージェント × 2 OS (全 6 セル) の
  グローバル hook と機能回避策の全体パリティは、`nix/tests/agent-parity-matrix.toml` を正本として `tests/agent_parity_matrix.rs` (Windows 側 3 列) と
  `nix/tests/agent-parity-matrix.test.sh` (Linux 側 3 列) が双方向照合する (グローバル hook や回避策を追加・削除・変更したときは同じ PR でマトリクスも更新する)。2 つ以上の答えの合わせ方 (`src/hooks/entry.rs`) も `bash-hooks.sh` と突き合わせる。ref-review-gate (`src/hooks/ref_review/`) は、写した元の repo の skill の `pr_gate` (Go) の sha256 と定数の表をどの OS でも
  比べ、Linux の CI が同じ入力 (見本と、組み合わせて作ったコマンド) を、go で作った元にも流して突き合わせる (`tests/ref_review_gate.rs`。
  `DOTFILES_WIN_GO_PARITY=1`。手元の Linux でも go があれば流れる)。JSON の数の字の書き方
  (jq 1.7 から数の字を保って書く。`1e2` → `1E+2`・`1.50` はそのまま) は `jv.rs` の単体の試験で比べる。`google-ime` (`src/steps/google_ime/`) は、組み立てたバイト列・digest・テキストへ戻したもの・
  取り込みが pjp-google-ime と 1 バイトも違わないかを突き合わせる。pjp-google-ime は、`PJP_GOOGLE_IME` (exe のパス) が無ければ nix で
  repo の flake (`nix/`) から作る (`DOTFILES_WIN_NIX_PARITY=1` なら作れないと落ちる)。protobuf の型の表 (`pb.rs`) は `nix/pkgs/pjp-google-ime/proto/` の
  .proto の写しと突き合わせるので、.proto を写し直したら表も直す。`pin-updates` (`src/steps/pin_updates/`) は、`check-winget-version.sh --json --dates <名前>`・
  `check-herdr-app-version.sh --json` と runner を、同じ作り物の GitHub (bash の版の偽の `gh` には REST の形の答えのファイルを置き、偽の `gh` が
  bash の版の GraphQL の問い合わせに答える。runner には GraphQL の答えに直して渡す)・同じ偽の `curl`・
  同じ作り物の repo のファイルで流し、新しい版と見送り・出てから 7 日たったか・確かめられなかったときの stderr の行 (repo のファイルの誤り) か出た日の
  失敗が同じかを突き合わせる。同じ作り物で流した `windows-pin-updates.sh --candidates --json --grace 7` の猶予 7 日の上げ先が、runner の知らせる版の
  いちばん新しいものと同じかも見る (本物の ps1・見送りの一覧・`releases.json` は runner だけの試験で読む)。版の並べ方は `sort -V` と、HTTP の日時は `date -d` と
  比べる。名前ごとの題・ps1・param・変数・版の形・出た日の取り方は、bash の版が流れない Windows の CI でも `check-winget-version.sh` の字と比べる。`op-reason` (ps1 の手順の型の `src/steps/ps1.rs`) は、
  PATH に `pwsh` があれば、本物の `Install-OpReason.ps1` の `-Check` (置き場所を一時ディレクトリに向ける) で流す (`src/steps/op_reason_ps1.rs`)。`local-env`
  (`src/steps/local_env.rs`) は、`nix/scripts/bootstrap-local-env.sh` を同じ skill の断片と同じ env のファイルから流し、何をしたか・欄の外のバイト・
  skill の節・欄に入れなかった断片・移した名前・印の行番号が同じかを突き合わせる (欄の前置きと dotfiles の節は Windows のものなので比べない)。
  `notion-tokens` (`src/steps/notion_tokens.rs`) は、runner が書いた `notion-tokens.json` と同じ env から `nix/scripts/bootstrap-notion-tokens.sh` を流し、
  入っている・いないとしたプロファイル・入れ方の行・宣言が無いときの知らせが同じかを突き合わせる (頭の BOM と空白だけの値の数え方、権限 (Linux は
  mode、Windows は ACL) は比べない)。`notion-tokens.json` の中身と宣言を止めるか通すかは、`tests/claude_parity.rs` が Linux の
  `nix/lib/notion-tokens.nix` の stateText と assertions (`nix eval`) と突き合わせる。ACL の読み方は、Windows の CI で本物の PowerShell と `icacls` で
  確かめる。`claude-tokens.json` の中身と `[claude.tokens]` を止めるか通すかも、`tests/claude_parity.rs` が `nix/lib/claude-tokens.nix` の stateText と
  assertions と突き合わせる (素の claude の `default` だけは、Nix が通し Windows が止める)。宣言のある既定のアカウント (token のアカウントにするもの。
  `accounts::token_defaults`) も、同じ宣言の Linux の claude.nix が claude-account の package に渡す `tokenDefaults` (`lib.mkHome` で組んだ作り物の
  ホスト) と突き合わせる。`claude-account audit` (`src/token_audit.rs`) の表・判定・文は
  Linux の `nix/pkgs/claude-account/claude-account.sh` の `cmd_audit` を写したもので、単体の試験 (`src/account_cli.rs`) が同じ字の行を見る。bash の版を
  直したら、Rust の写しも同じに直す

### claude-skills と Windows のハブ (W0-2)

claude-skills (private な skill 置き場。Rust の道具の shim `pjp-skills`) を Windows の Claude Code で使い、herdr-app と hc のハブ `%USERPROFILE%\h` を
作る手順 (claude-skills の spec `docs/superpowers/specs/2026-11-15-windows-herdr-app-hc-design.md` の §9 の Windows の項目。経緯は dotfiles-private の
ADR 064 (`docs/adr/064_win_w02_claude_skills_hub_*`)。ハブと子の道具・mod pjp-spaces・土台の skill を公開の dotfiles に移した経緯は ADR 124
(`docs/adr/124_*`))。どれも Windows にしか無い手順で、`dotfiles apply` が流す (ホストの値は要る。
[ホストの値](#ホストの値))。agent-skills-private (旧 claude-skills) は private な repo なので、`privateSkills` のホストは `pjpPrivateRepos = true` と `windowsGh = true` も書き、bootstrap を
`-Private` で流す。ハブ (`herdrHub`) は `pjpPrivateRepos` も `windowsGh` も要らない: 道具 (`pjp`・`pjp-hub` など) は手順 `pjp-tools` が公開の Release から置き、
mod `pjp-spaces` と土台の skill (`pjp-hc-hub` ほか) は dotfiles にある (claude-skills の足し分があれば、それも重ねる)。Linux の側は `nix/README.md` の
「claude-skills の Rust の道具 (shim の pjp)」と「hc の skill」。

```powershell
dotfiles --self-update             # runner は clone を取得しない。先に clone を進める (gh の資格情報で HTTPS を通す。上の「clone を進める」)
dotfiles check                     # W0-2 の手順の差も出る (何も書かない)
dotfiles apply --dry-run           # することを出す
dotfiles apply                     # 揃える
pjp doctor                         # shim・clone・toolchain・外の道具を確かめる (新しい PowerShell で)
```

| 手順 | すること | 気をつけること |
| --- | --- | --- |
| `claude-env` | `settings.json` の `env` に `GIT_CONFIG_*` (commit・tag を無署名に・GitHub の ssh の URL を https に読み替え・資格情報を `gh auth git-credential` から) と、`CLAUDE_CODE_PLUGIN_PREFER_HTTPS=1`・`CLAUDE_CODE_SEND_FEEDBACK=0`・`DISABLE_FEEDBACK_COMMAND=1`・`DISABLE_AUTOUPDATER=1`・`DISABLE_INSTALLATION_CHECKS=1`・`FORCE_AUTOUPDATE_PLUGINS=1`・`GCM_INTERACTIVE=never`・`CLAUDE_CODE_USE_POWERSHELL_TOOL=1` を足す。Linux の `bootstrap-claude-env.sh` と同じ書き方 (この手順のキーの古い組を外し、ほかの組は残して番号を振り直す)。`CLAUDE_CODE_SEND_FEEDBACK=0`・`DISABLE_FEEDBACK_COMMAND=1` は Claude の会話からの feedback の送信 (Claude が下書きする feedback と `/feedback`・`/bug`・`/share`) を止める (Linux と同じ。[`nix/README.md`「Claude の会話からの feedback の送信を止める」](../nix/README.md#claude-の会話からの-feedback-の送信を止める))。`DISABLE_AUTOUPDATER=1`・`DISABLE_INSTALLATION_CHECKS=1`・`FORCE_AUTOUPDATE_PLUGINS=1` は Claude Code の自動更新を止め (版は手順 `claude-code` が `nix/pkgs/claude-code/releases.json` の版に揃える。止めないと、自分を native の install と読んで `%USERPROFILE%\.local\bin` に新しい版を入れる)、native の置き場所の警告を出さず、plugin の自動更新は続ける (Linux と同じ。[Claude Code](#置き場所と自動更新))。`CLAUDE_CODE_USE_POWERSHELL_TOOL=1` は Claude Code の PowerShell の tool を明示で有効にする (Windows だけ。Git Bash のある Windows では既定で有効のはずだが既定に頼らず、Bash の deny の規則を足しても切れないようにする。コマンドを読む hook は `Bash\|PowerShell` に張る) | ほかのキーと順は残す。書く前の中身を `%LOCALAPPDATA%\dotfiles\state\claude-settings\backup\` に写す (10 回分)。Git for Windows の system の設定には Git Credential Manager (`credential.helper = manager`) があり、gh より先に呼ばれる。窓を出して止まらないよう `GCM_INTERACTIVE=never` を足す (gh で通った token は GCM にも保存される)。空の値で helper を消す組は足さない (Windows では空の値の env が消えやすく、欠けると git が全部落ちる)。feedback の口が止まり PowerShell の tool が出るのは、起動し直した Claude Code から (実行中の会話は起動したときのままのことがある) |
| `notion` | ホストの値の `[notion]` (旧 `[claude.notion]`) から `notion.json` を書き、残存する旧 `claude-notion.json` を削除する | dotfiles が持つファイルなので、違えば書き直す |
| `claude-skills` | clone の中身を 1 つずつ `~/.claude/<種類>/` へ。ディレクトリは実体ビルド展開または junction (`cmd /c mklink /J`)、ファイル (`rules/*.md` など) はコピー (記録 `%LOCALAPPDATA%\dotfiles\state\claude-skills.deployed.json`)。clone の場所を `%USERPROFILE%\.local\state\dotfiles\agent-skills-private-dir` に書き、残存する旧 `*-skills-dir` を削除する | README.md は除く。同じ名前の実体 (手で置いたディレクトリなど)・別の先へのリンク・記録の無い違う中身のコピーは飛ばして ⚠ で知らせる (コピーは `--force` で上書き)。clone から消えたものは外す (junction の先は消さない)。ファイルはコピーなので、clone を pull したら `dotfiles apply` で写し直す |
| `pjp` | shim (`<CARGO_HOME>\bin\pjp-skills.exe`) が無い・起きない・版 (`pjp-skills --version`) が違うときだけ `cargo install --locked --root <使い捨て>\root --target-dir <使い捨て>\target --path <clone>\crates\pjp-shim` (clone の中で、clone の toolchain で) を打ち、出来た `pjp-skills.exe` (無ければ `pjp.exe`) を `pjp-skills.exe` の名前で置く。前の手順が `cargo install` で入れた `<CARGO_HOME>\bin\pjp.exe` は、cargo の記録 (`<CARGO_HOME>\.crates.toml`) に pjp-shim の bin `pjp.exe` があれば `cargo uninstall --root <CARGO_HOME> pjp-shim` で外す (`.cargo\bin` は PATH で `dotfiles\bin` より前にあり、公開の入口 `pjp` を覆うため)。順は、使い捨ての root に作る → 前の shim を外す → 作った shim を置く。毎回 `pjp-skills --build` | 入口 `pjp` (公開の道具。手順 `pjp-tools`) は claude-skills の道具を `pjp-skills` に渡す。前の shim は、公開の入口 (`%LOCALAPPDATA%\dotfiles\bin\` の `pjp.exe` と `pjp-hub.exe`) がまだ無いか、その置き場が runner の PATH に無ければ外さず、残すことを ⚠ で知らせる (`dotfiles apply --steps pjp` だけを打った・同じ apply の `pjp-tools` が止まった・`pjp-tools` がユーザーの PATH に足した直後の流し。外すと `pjp` が無くなり、ハブの hook の `pjp hub guard` も効かなくなる。`pjp-tools` を流し、置き場が PATH に入った新しいシェルでの apply で外れる)。新しい shim を作るのが落ちたら、前の shim は外さない (claude-skills の道具は前の shim で動き続ける)。前の dotfiles が bin を 2 つとも入れた形 (記録に `pjp-skills.exe` もある) は、外すと `pjp-skills.exe` も消えるので、版が同じでも作って、外した後に置き直す。記録に無い `pjp.exe` (ほかのもの) は外さずに ⚠ で知らせる (要らなければ手で消す)。`<CARGO_HOME>` に `pjp.exe` も cargo の記録も残さないよう、使い捨ての root に入れてから写す。pjp・pjp-skills を使っている会話・端末があると、外す・入れ替えるのが落ちることがある (止めてから流し直す) |
| `hc-hub` | 手順 `pjp-tools` が置いた公開の `%LOCALAPPDATA%\dotfiles\bin\pjp-hub.exe` を絶対パスで打つ (agent-skills-private の shim は使わない)。`pjp-hub.exe check` で差を見て、差があれば `pjp-hub.exe init` (引数なし。`%USERPROFILE%\h`) | `pjp-hub.exe` が無ければ、手順 `pjp-tools` が置いていないと出して止まる (`dotfiles apply --steps pjp-tools`。ほかの手順は進む)。まだハブでない場所に雛形の外のものがある・別の repo の中などでは、`pjp-hub.exe init` が何も書かずに止まる (runner は ⚠ でわけを出す)。終了コード 2 (git が無いなど) は道具の文を ※ に添えて止まる。ハブで動いている Claude Code の会話には、作った後から hook (`pjp hub guard`) が効く |
| `hc-skill`・`herdr-app-skill` | `<道具> --skill` に頭 (frontmatter と版のコメント) を足して `~/.claude/skills/<道具>/SKILL.md` | 道具は PATH → 公式の置き場所 (`%LOCALAPPDATA%\Programs\herdr-core\hc.exe`・`…\herdr-app\herdr-app.exe`) の順に探す。手で置いた写しも書き直す。道具を上げたら `dotfiles apply` で作り直る |
| `op-reason-skill` | 入れた op-reason の `SKILL.md` (frontmatter つき) をそのまま `~/.claude/skills/op-reason/SKILL.md` | `onePassword` のホストだけ。手で置いた写しも書き直す。op-reason を上げたら `dotfiles apply` で写し直る ([op-reason の手引き (skill)](#op-reason-の手引き-skill)) |

- junction を手で外すなら `cmd /c rmdir "%USERPROFILE%\.claude\skills\<名前>"` (先は消えない)。Windows PowerShell 5.1 の `Remove-Item -Recurse` を junction に
  打たない (先の中身まで消すことがある)
- dotfiles の `CLAUDE.md`・skill・hook・status line・skillOverrides は次の節 ([Claude Code の設定](#claude-code-の設定))
- まだ後の PR: plugin・`c` の `--no-chrome`・Defender の除外。pjp-spaces (W2-4) は
  [herdr-app の印 (pjp-spaces)](#herdr-app-の印-pjp-spaces)、pjp が読む API キーの置き場 `~/.config/pjp/env` は
  [マシンローカルの環境変数](#マシンローカルの環境変数-configpjpenv)。clone の更新は、runner ではなく PowerShell の `dotfiles --self-update` が受け持つ
  ([clone を進める](#clone-を進める-dotfiles---self-update))

### マシンローカルの環境変数 (`~/.config/pjp/env`)

そのマシンでしか使わない API キー (Notion の `PJP_NOTION_TOKEN_<名前>` など) の置き場。Windows では `%USERPROFILE%\.config\pjp\env`
(`XDG_CONFIG_HOME` があれば `<XDG_CONFIG_HOME>\pjp\env`) で、claude-skills の pjp がこのファイルを直に読む (Windows ではシェルが環境へ読み込まない)。
runner の手順 `local-env` (`privateSkills` のホスト) がファイルを置き、頭の「dotfiles が書く欄」を書き直す。Linux の `bootstrap-local-env`
([`nix/README.md`「マシンローカルの環境変数」](../nix/README.md#マシンローカルの環境変数-configpjpenv)) と同じ印と書き直し方で、Windows で変えたところと
その経緯は dotfiles-private の ADR 105 (`docs/adr/105_win_local_env_*`)。Windows にしか無い手順で、`dotfiles apply` が流す。

```powershell
dotfiles check --steps local-env              # 差を見る (何も書かない)
dotfiles apply --steps local-env              # 無ければ作り、欄を書き直す
notepad "$env:USERPROFILE\.config\pjp\env"     # 値は欄より下に書く
```

値は欄 (`# >>> dotfiles` で始まる行から `# <<< dotfiles` で始まる行まで) より下に、行頭から `KEY=VALUE` で書く (例: `PJP_NOTION_TOKEN_PERSONAL=ntn_…`)。
クォートも展開もしない。pjp は打つたびに読むので、書いた後に開き直すものは無い。

| ファイルの様子 | すること |
| --- | --- |
| 無い | 欄だけのファイルを作る (UTF-8・改行は LF) |
| 印が 1 組 | 印の間を新しい欄に替える。印より上と下は 1 バイトも変えない |
| 印の間に `#` で始まらない行がある | その行を元の順のまま終わりの印のすぐ下へ移し、変数名を `!!` で知らせる (値は出さない) |
| 印が無い (空のファイルも) | 欄を頭に足す。今の行は 1 行も消さない (頭の UTF-8 の BOM は外す) |
| 印が壊れている・symlink・普通のファイルでない・NUL を含む (UTF-16 で保存した・UTF-16 の行を足した)・`env.bak` がディレクトリ・読み取り専用 (書き直すことがあるとき)・`XDG_CONFIG_HOME` が相対パス | 書かずに ⚠ で知らせる |

- 書き上がりが今と同じなら何も書かない。違えば前の版を同じディレクトリの `env.bak` (1 世代) に写し、一時ファイルから置き換える
- 欄の節は、`%USERPROFILE%\.claude\skills\*\pjp-env.txt` (`claude-files` と `claude-skills` がつないだ skill の断片) から名前の順に組む。Linux の欄にある
  dotfiles の節 (`nix/pjp-env/dotfiles.txt`) は入れない (Linux の setup が環境変数として読むもので、Windows では読むものが無い)。Windows で効くのは、
  pjp がこのファイルから読む変数だけ
- 印に化ける行・行の途中の制御文字を持つ断片と、名前に英数字と `. _ -` 以外の字がある skill は欄に入れず、⚠ で知らせる (欄はほかの断片で書く。
  断片の書き方は [`nix/files/claude/skills/README.md`「環境変数を受け取るとき」](../nix/files/claude/skills/README.md#環境変数を受け取るとき-pjp-envtxt))
- 文字コードは UTF-8 (BOM は無くても有ってもよい)。改行はファイルに合わせる (CR があれば CRLF、無い・新しいファイルは LF)。メモ帳はどちらの改行も
  そのまま保つ。Windows PowerShell 5.1 のリダイレクト (`>`・`>>`) と `Out-File` は既定で UTF-16 で書く (`>>` は UTF-8 のファイルに UTF-16 の行を
  足す) ので、このファイルに使わない (pjp も読めない)。足してしまったら、その行を消して書き直す
- 権限は締めない (`%USERPROFILE%` の下は、継いだ ACL で本人と SYSTEM・Administrators だけが読める)。書き直すたびに、env と `env.bak` は置き場所の
  ディレクトリの ACL を継ぐ (ファイルにだけ付けた ACL は残らない)。`XDG_CONFIG_HOME` で `%USERPROFILE%` の外に置くなら、そのディレクトリの ACL を確かめる。
  Notion の API キーを宣言したホストでは、手順 `notion-tokens` が env の ACL を見て知らせる (下の節。書き換えない)
- 値を守るために読み取り専用にしたファイルは、欄が最新のうちはそのまま ✔ で、欄を書き直すことがあるときだけ ⚠ になる (`attrib -r` で外してから流し、
  要れば `attrib +r` で付け直す。書き直したファイルは読み取り専用でなくなる)

#### Notion の API キーの宣言 (`[notion.tokens]`)

Notion を `ntn login` でなく API キーで使うマシンは、どのプロファイルにどの種類の API キーを使うかを、ホストの値に書く (Linux の
`dotfiles.notion.tokens` と同じ名前と形。旧 `[claude.notion.tokens]` も後方互換エイリアスとして受理。[`nix/README.md`「Notion の API キーの種類を宣言する」](../nix/README.md#notion-の-api-キーの種類を宣言する))。
値 (token) は書かない。

```toml
[notion.tokens.personal]
kind = "personal"                                  # "integration" (integration の API キー) か "personal" (個人用アクセストークン)
item = "op://<vault の ID>/<項目の ID>/<欄の ID>"   # 元の値の 1Password の参照。欄まで書く。分かるまで書かない (null)
```

| キー | 値 |
| --- | --- |
| `tokens` の下の名前 | プロファイルの名前 (`profiles.toml` の名前と同じ形。英小文字か数字で始め、英小文字・数字・`-` と `_` だけ)。変数名は名前を大文字にし、`-` を `_` にしたもの (personal → `PJP_NOTION_TOKEN_PERSONAL`) |
| `kind` | `integration` (integration の API キー)・`personal` (個人用アクセストークン)。書かなければ止まる |
| `item` | 元の値を置いた 1Password の参照。欄まで書く: `op://<vault の ID>/<項目の ID>/<欄の ID>` (セクションがあれば `op://<vault>/<項目>/<セクション>/<欄>`)。`pjp-op-ref` が出す ID の形の参照で、値ではない。書かなければ null |

次のときは runner が止まる (終了コード 2): 名前の形が違う・同じ変数になる 2 つの名前 (`my-ws` と `my_ws`)・知らないキー・`kind` が無いか 2 つの外・
`item` が欄まで書いた `op://` の参照でない (値そのものを書いたときも)。止める文には `kind` と `item` に書いた字を出さず、名前だけを出す (Nix の
`nix/lib/notion-tokens.nix` と同じ見方)。

手順 `notion-tokens` (order 55。`windowsClaudeCode`・`windowsAgy`・`windowsCodex`・`privateSkills` のいずれかのホスト) は、Linux の home-manager (`notion-tokens.json` を置く) と setup の
`bootstrap-notion-tokens.sh` (知らせる) を 1 つにしたもので、check・dry-run・apply のたびに次をする:

1. `%USERPROFILE%\.local\state\dotfiles\notion-tokens.json` を書く (Linux と同じ中身。宣言が無くても `{"tokens":{}}`。check と dry-run は書かない)。
   読むのは claude-skills の棚卸しの道具 (`pjp notion-token-audit`)
2. 宣言したプロファイルごとに、`~/.config/pjp/env` (local-env と同じ置き場所) に変数の行があるかを、値を出さずに数える。無ければ ⚠ と、入れ方
   (ユーザーが自分の端末で `pjp notion-profile set-token <名前>` を打つ。`item` があればその参照) を出す。宣言が無ければ env を見ない
3. env があれば ACL を見る。読む権限を許す規則が、本人 (今のユーザー)・SYSTEM・Administrators のほかにもあれば ⚠ と直し方を出す
   (`%USERPROFILE%` の下は、継いだ ACL でこの 3 つだけが読める。runner は ACL を書き換えない)

```powershell
dotfiles check --steps notion-tokens      # 行の有る無しと ACL を見る (何も書かない)
dotfiles apply --steps notion-tokens      # notion-tokens.json を書き、同じく確かめる (set-token で入れた後の確かめにも)
```

- 行は、頭が `<var>=` で、`=` の後ろの値が空白だけでない行 (Windows でこのファイルを読む pjp と、棚卸しの道具と同じ数え方。ファイルの頭の
  UTF-8 の BOM は外して読む)。`#` で始まる行・頭に空白のある行・`export <var>=` の行は数えない
- env が無い (行が無いのと同じく知らせる。作らない)・symlink・普通のファイルでない・NUL がある (UTF-16 で保存した)・`XDG_CONFIG_HOME` が
  相対パスのときも ⚠ で知らせる (書き換えない)
- ACL は PowerShell の `Get-Acl` で読む。拒む規則と、自分に効かない規則 (InheritOnly・CREATOR OWNER) は数えない (拒む規則を差し引かないので、
  読める側に寄せて知らせる)。env は書き直すたびに置き場所のディレクトリの ACL を継ぐので、直すならディレクトリの ACL を直す
- 入れてからの日数は出さない (Linux の setup の知らせと同じ)。日数と回す時期は claude-skills の棚卸しの skill (`pjp-notion-token-audit`) が見る
- 値はユーザーが入れる。Claude は `set-token` を打たず、env と `env.bak` を開かず、値を読まない・書かない・出さない
  ([`nix/files/agents/INSTRUCTIONS.md`](../nix/files/agents/INSTRUCTIONS.md) の「シークレット」の例外と `pjp-secrets`。わけと守りは dotfiles-private の ADR 112 と、
  それを Windows へ広げた ADR 114)
- env に行が入るまで、Windows の pjp は今までどおり `ntn login` で Notion に入る

### 公開の skill 置き場 (agent-skills)

どの環境でも使える公開の skill (`pjp-drawio`・`pjp-plantuml`・`pjp-d3js`・`pjp-dep-tools`・`pjp-dep-release-age`・`pjp-gh-pr-create`・`pjp-gh-repo-create`・
`pjp-repo-multi-agent`) は、public な [pollenjp/agent-skills](https://github.com/pollenjp/agent-skills) にある (Linux の側と考え方は
[`nix/README.md`「公開の skill 置き場 (agent-skills)」](../nix/README.md#公開の-skill-置き場-agent-skills))。Windows では次のように揃える。

- clone は bootstrap が作る (どの形でも資格情報なしの HTTPS で `%USERPROFILE%\ghq\github.com\pollenjp\agent-skills`。[bootstrap](#bootstrap-新しい-windows-で最初に流す))。
  進めるのは `dotfiles --self-update` で、clone が無ければ同じく資格情報なしで clone する ([clone を進める](#clone-を進める-dotfiles---self-update))。runner は clone を
  取得しない。手順 `bootstrap` の `-Check` も agent-skills の行を出す
- この節を足す前の PC は、初めの 1 回を `dotfiles --self-update` (apply を付けない) にする。開いている `dotfiles` 関数が呼ぶ self-update の script は
  pull する前に読んだ古いもので agent-skills を知らず、dotfiles を進めるだけだから。続けて `dotfiles --self-update apply` を打つと、新しい script が
  agent-skills を clone してから揃える。初めから `dotfiles --self-update apply` を打つと、その apply では dotfiles の `*-files` が前に置いた 8 個を
  片付け、`*-agent-skills` は clone が無くて置けない (manual で `dotfiles --self-update` を勧める)。もう一度 `dotfiles --self-update apply` を打てば揃う
- 配るのは runner の手順 `claude-agent-skills`・`agy-agent-skills`・`codex-agent-skills` (order 51。各エージェントの道具 `windowsClaudeCode`・
  `windowsAgy`・`windowsCodex` で on になり、`privateSkills` によらない)。clone の `skills/` を各エージェント向けに実体ビルド展開して
  `~/.claude/skills\`・`~/.gemini\config\skills\`・`~/.codex\skills\` へ記録つきで置き (記録 `%LOCALAPPDATA%\dotfiles\state\<手順の id>.deployed.json`)、clone から消えた
  ものを片付ける。clone の場所は `AGENT_SKILLS_DIR`・dotfiles の clone の隣・控え `%USERPROFILE%\.local\state\dotfiles\agent-skills-dir` の順に探し、
  控えに今の場所を書く (agent-skills-private の skill もここから clone を探す)。clone が無ければ manual で `dotfiles --self-update` を勧め、clone に
  `skills/` が無ければ (agent-skills の main がまだ skill を持たない) manual で、前に配ったものを片付けない
- dotfiles の `nix/files/claude/skills/` か agent-skills-private の `skills/` (`privateSkills` のホスト) に同じ名前がある skill と、mod を兼ねる skill
  (`.claude-plugin/plugin.json` がある) は配らず ⚠ で知らせる (agent-skills の方が譲る。どちらかから消す)。ただし agent-skills-private の `SKILL.md` に
  `metadata.pjp-public-export: true` があれば、agent-skills の方はその正本から `pjp render export-public` で作った写し (意図した両持ち) なので、⚠ に
  せず「張らない」の行だけを出して private の方を配る
- render は Linux と同じ pjp-render (`nix/pkgs/pjp-tools/crates/pjp-render`。runner が path で読む) で、公開範囲は public (`<!-- @private -->` の文は
  出さない)。private の `*-skills` は private、dotfiles の `*-files` は public で展開する
- dotfiles の `claude-files`・`agy-files`・`codex-files` と private の `*-skills` (order 50) の後に流れるので、それらから agent-skills へ移った skill は
  同じ apply で入れ替わる (前のコピーを片付けた後に置く)。`local-env` (50) より後なので、agent-skills の skill の `pjp-env.txt` が欄に載るのは次の apply から

### superpowers の skill (agy・Codex)

superpowers (`obra/superpowers`) の skill を、Antigravity (agy) と Codex CLI の skill の置き場に配る (Linux の側と考え方は
[`nix/README.md`「superpowers を agy・Codex に配る」](../nix/README.md#superpowers-を-agycodex-に配る))。Claude Code には配らない (公式の plugin で入れる)。
念押しの run-through ([Claude Code の設定](#claude-code-の設定) の念押しの表) の場面は、これで agy・Codex にできる。

- 配るのは runner の手順 `agy-superpowers`・`codex-superpowers` (order 52。道具 `windowsAgy`・`windowsCodex` で on)。版・tag の zip の SHA-256・配る skill の
  名前は dotfiles の clone の `nix/pkgs/superpowers/release.json` (Linux と同じ 1 か所)
- 写しの置き場 `%LOCALAPPDATA%\dotfiles\superpowers\<版>-<SHA-256 の頭 12 字>\` に、配る skill が揃い印 (`verified`) があれば使う。無ければ apply が zip
  (`https://github.com/obra/superpowers/archive/refs/tags/v<版>.zip`) を落とし、SHA-256 を照らし、解いて `skills/` の下の名前を照らしてから置き、ほかの版の
  写しを消す (zip の comment の commit は Linux の Nix の build が照らす)。check と dry-run は落とさず、写しが無ければ「apply で落とす」と知らせる
- 写しの skill の dir の全部のファイル (`scripts\` なども) を、中身を変えずに `%USERPROFILE%\.gemini\config\skills\<名前>\`・`%USERPROFILE%\.codex\skills\<名前>\`
  へ記録つきで写す (記録 `%LOCALAPPDATA%\dotfiles\state\<手順の id>.deployed.json`)。版を上げて消えた skill・ファイルは片付け、記録の無い違う中身のファイルは
  衝突として触らない (`--force` で上書き)。無効 skill (`claude-code/skip-skills.txt` など) は配らない
- 落とせない・SHA-256 や skill の名前が合わないときは ⚠ (前に配ったものはそのまま)。版を上げるのは Linux と同じ手順 (`nix/README.md` の同じ節)

### Claude Code の設定

Windows の Claude Code (herdr-app のハブ) に、WSL の Claude Code と同じ決まり (dotfiles の `nix/files/claude/` の `CLAUDE.md`・skill と、settings.json の
hook・status line・skillOverrides・footer のリンク・モデルごとの値) を配る手順。Linux では `nix/home/modules/claude.nix` (home-manager) がファイルを置き、
`nix/scripts/bootstrap-claude-{hook,statusline,footer-links,model-settings,skill-overrides}.sh` が settings.json に書く。Windows では runner の 6 つの手順が同じことをする
(経緯は dotfiles-private の ADR 065 (`docs/adr/065_win_claude_config_*`))。T3 Code の会話だけに足す設定は、Linux に無い手順 `claude-t3` が置く
([T3 Code の会話だけの設定](#t3-code-の会話だけの設定))。どれも Windows にしか無い手順で、
`dotfiles apply` が流す (ホストの値は要る)。

```powershell
dotfiles check --steps claude-files,claude-hook,claude-statusline,claude-footer-links,claude-model-settings,claude-skill-overrides,claude-t3   # 差を見る (何も書かない)
dotfiles apply --dry-run                                                                                                                       # することを出す
dotfiles apply                                                                                                                                 # 揃える
```

| 手順 | すること | 気をつけること |
| --- | --- | --- |
| `claude-files` | `CLAUDE.md` を、`claude-code/CLAUDE.windows.md` (Windows の冒頭) + 空行 + `nix/files/agents/INSTRUCTIONS.md` (`claude` 展開) (+ `devTracker` のホストは `nix/files/agents/INSTRUCTIONS.dev-tracker.md`、それ以外で `windowsCcPages` のホストは `nix/files/agents/INSTRUCTIONS.cc-pages-tracker.md`) にして置く (改行は LF)。公開 skill (`nix/files/claude/skills/`) は `claude` 向けに実体ビルド展開 (`@SKILL_DIR@` 置換・旧 junction 安全移行。`.claude-plugin/plugin.json` がある skill のみ junction 例外)、`agents/`・`commands/` は従来どおり置く (`claude-code/skip-skills.txt` と `groups.json` の依存表で選別)。runner の exe を `%USERPROFILE%\.claude\hooks\dotfiles-claude.exe` に写す (hook と status line の口) | `CLAUDE.md` と展開ファイルは記録つきのコピー (`%LOCALAPPDATA%\dotfiles\state\claude-files.deployed.json`)。Windows 側で変えた・記録の無い違う中身は衝突で飛ばす (dotfiles に取り込むか、`dotfiles apply --steps claude-files --force` で上書き)。exe は dotfiles が持つ生成物で、違えば書き直す。動いている exe は上書きできないので、退けてから置く (退けたものは次に消す)。土台の skill は `agent-skills-private` (旧 `claude-skills`) にも同じ名前がある間はその写しに譲る |
| `claude-hook` | `settings.json` の `hooks` に、hook の口を exec form (`command` に exe の絶対パス、`args` に `claude-hook <名前>…`) で登録する (同じ event・matcher・if の hook は 1 件にまとめる)。event・matcher・if は Linux の `bootstrap-claude-hook.sh` の同じ hook の行と同じ。ただしコマンドを読む hook は PowerShell の tool にも登録する (matcher の `Bash` は `Bash\|PowerShell`、if で絞る pr-assignee-nudge・video-offer-nudge は `PowerShell(gh pr create *)` の組も足す)。Linux に同じ名前の bash の版の無い ref-review-gate (repo の skill の `pr_gate` の写し) と op-guard (`op`・`op.exe` の直打ちを止める) は `PreToolUse` の `Bash\|PowerShell` に置く。SSH の中継を使うホスト (`opReasonSshRelay`) では、op-reason の SSH の理由の hook も `PreToolUse` の `Bash\|PowerShell` に置く ([op-reason の SSH の理由の hook](#op-reason-の-ssh-の理由の-hook)) | shell を通さないので、Git Bash が見つからない会話でも PowerShell が command を読まない (shell form の PreToolUse の hook は、Git Bash が無いと失敗が tool を止めうる)。この手順の口 (`dotfiles-claude.exe`) の登録で今は入れない組は外す。ほかの hook (ハブの `pjp hub guard` などのプロジェクトの hook は別のファイル) とキーの順は残す |
| `claude-statusline` | `settings.json` の `statusLine` を `~/.claude/hooks/dotfiles-claude.exe claude-statusline` にする (別の値は置き換える)。ホストの値の `[ccPages] port` を書いたホストは、後ろに `--cc-pages-port <port>` を足す (status line の 📄top が指す cc-pages の port。[cc-pages](#cc-pages)) | status line は Git Bash (無ければ PowerShell) が読む shell の文なので、Claude Code の docs のとおり `~` と `/` で書く。port は数字だけなので、どちらの shell でも同じに読む |
| `claude-footer-links` | `settings.json` の `footerLinksRegexes` を `nix/files/claude/footer-links.json` で丸ごと置き換える (cc-page の規則の port は、ホストの値の `[ccPages] port`。書かなければ cc-pages の既定の 7777。Linux と同じく `windowsCcPages` によらない) | 手で足した項目も消える (Linux と同じ。足すなら repo の `footer-links.json`) |
| `claude-model-settings` | `settings.json` の `modelSettings.<モデル>.<キー>` に `nix/files/claude/model-settings.json` の値を書く (今は `claude-opus-5-6` と `claude-opus-5-5` の `autoCompactWindow` を `1000000`)。Linux の `bootstrap-claude-model-settings.sh` と同じ書き方 | ファイルにあるモデル・キーだけを書き、同じモデルのほかのキー・ほかのモデルは残す (ファイルから外したキーも消さない)。Claude Code の「Autocompact now defaults to …」の選択で Apply を選んで下げた窓は、次の apply で戻る。`~/.claude-<名前>\settings.json` は `~/.claude\settings.json` への symlink なので、claude-<名前> にも効く。わけは `nix/README.md` の「auto-compact の窓を 1M に固定する」 |
| `claude-mq-trust` | 既存の通常ファイル `%USERPROFILE%\.claude.json` および全アカウント (`personal`・`work` と `accounts.json` 登録分) の `%USERPROFILE%\.claude-<名前>\.claude.json` に、`pjp mq` 専用ワーカーディレクトリ (`C:/Users/<user>/.local/state/pjp/mq/worker`) の `projects["<path>"].hasTrustDialogAccepted = true` を事前追記する (Linux の `bootstrap-claude-mq-trust.sh` と同じ契約) | 未ログインアカウント用に新規ファイルは作らない。他キー・他プロジェクト (大文字小文字違いを含む)・順序を保持し、直前再読込チェック付き原子的置換 (リトライ 3 回) で並行書き込みを守る。symlink・非ファイル・JSON 破損・競合超過時は壊さずスキップ。order は 60 |
| `claude-skill-overrides` | `settings.json` の `skillOverrides` に、`pjp-cc-pages-tracker` (`!devTracker && windowsCcPages` で on / off)・`pjp-dev-tracker` (ホストの値の `devTracker` で on / off)・`pjp-t3-hub` (いつも off。T3 Code の会話だけが `--settings` で on にする)・pack の skill (入口 `pjp-pack-<pack>` があれば `name-only`)・claude.ai から同期された skill (`anthropic-skills:<名前>` を `user-invocable-only`) を書く。選び方は Linux の `bootstrap-claude-skill-overrides.sh` と同じ | 書いた key は `%LOCALAPPDATA%\dotfiles\state\claude-skill-overrides.applied.json` に控え、書かなくなったら戻す (`pjp-cc-pages-tracker`・`pjp-dev-tracker`・`pjp-t3-hub` は控えずにいつも書く)。手で別の値を書いた key には触らない。order は 60 (claude-files と claude-skills が skill をつないだ後) |
| `claude-t3` | `claude-code/t3/` の `settings.json`・`CLAUDE.t3.md` を `%USERPROFILE%\.claude\t3\` に置き (改行は LF。JSON は object かを確かめてから置く)、T3 の Launch arguments の文を出す (`windowsT3Code` のホストでは `t3-code-settings` が書く。[T3 Code の会話だけの設定](#t3-code-の会話だけの設定)) | 記録つきのコピー (`%LOCALAPPDATA%\dotfiles\state\claude-t3.deployed.json`)。Windows 側で変えた・記録の無い違う中身は衝突で飛ばす (dotfiles の `win/claude-code/t3/` に取り込むか、`dotfiles apply --steps claude-t3 --force` で上書き)。置くファイルから外したものは、置いたままなら消す。T3 の設定は書かない |

- settings.json を書く手順 (`claude-env` も) は、どれも自分の持つキーだけを直し、ほかのキーと順を残す。キーの順を見ずに同じなら書かない。書く前の中身を
  `%LOCALAPPDATA%\dotfiles\state\claude-settings\backup\` に写す (手順をまたいで、いちばん古いもの (dotfiles の手順が初めて書く前の中身) と新しい方から 10 個)
- 効くのは新しい Claude Code の会話から (hook・status line・skillOverrides。footer のリンクは実行中の会話にも次の turn から)。確かめるのは Claude Code の
  `/hooks`・`/skills` と、status line の表示
- `dotfiles-claude.exe` は runner の exe の写しで、`claude-hook`・`claude-statusline` と、hook public-vocab-guard の検査の CLI `public-vocab check|mark`
  (skill `pjp-public-vocab-check` が PowerShell の tool で呼ぶ。引数と出力は Linux の `public-vocab-guard.sh check|mark` と同じ)・hook ref-review-gate の
  印の CLI `ref-review mark|status` (repo の ref-review の skill の `pr_gate mark|status` と同じ印を、Go なしで付ける・見る) だけを受ける (ほかの
  コマンドは何もせずに知らせる。古い写しで runner
  を流さない。登録の `args` が欠けて引数なしで呼ばれても tool を止めないよう、終了コードは 0)。runner を作り直したら (clone を pull したら) `dotfiles apply`
  で写し直す
- hook の登録は、同じ event・matcher・if のものを 1 件にまとめる (`claude-hook xref-guard gist-guard …`)。shell の tool を打つたびに起きる exe は、
  PreToolUse なら 8 回でなく 1 回で、検査は thread で並べて流し、答えを 1 つに合わせる (`runner/src/hooks/entry.rs`。Linux の入口 `bash-hooks.sh` と
  同じ決まり。dotfiles-private の ADR 174)。検査ごとに panic と時間切れ (540 秒。登録の `timeout` の 600 秒より短い) を受けるので、1 つが落ちても・
  遅くても、ほかの検査の「止める」は返る。前の版の exe は名前を 1 つしか受けないので、`hooks\dotfiles-claude.exe` が runner と違う間は 1 本ずつ
  登録して知らせる (`claude-files` が写した後に手順が流れ直し、同じ `dotfiles apply` の中でまとまる。`--steps claude-hook` だけなら 1 本ずつのまま。
  `dotfiles check` は、まとめた形との差を出す)。agy・Codex の hook (`agy-hooks`・`codex-hooks`) も、口の exe に名前を並べて渡す同じ形で、1 回の tool で
  1 件だけが当たるようにまとめる (`runner/src/steps/hook_groups.rs`)

Windows に入れる hook と status line (Linux の `nix/files/claude/hooks/` の hook と `statusline-command.sh`、repo の ref-review の skill の PR の
関門 `pr_gate`)。bash の hook は jq が PATH に無いと黙って何もせず、Git for Windows は jq を同梱しないので、入れるものは Rust に写した
(`runner/src/hooks/`。ふるまいと文は bash の版と同じで、Linux の CI が同じ入力で突き合わせる)。手順 `mise-tools` が入れる jq には頼らない (mise の
shims の jq は、`mise trust` の要る `mise.toml` をまだ信頼していないディレクトリでは失敗する)。
Windows の Claude Code は PowerShell の tool を主の shell にする (Bash だけの matcher の hook は走らない) ので、
コマンドを読む hook は PowerShell の tool のコマンドも PowerShell の書き方で読む (`runner/src/hooks/guard/pslex.rs`。通す口は `$env:PJP_ALLOW_XREF='1';`
のように PowerShell の形。決めたことは dotfiles-private の `docs/adr/067_win_hook_guards_*`):

| hook | Windows | わけ |
| --- | --- | --- |
| `docs-guard.sh` | Rust に写して入れる | 小さい。Windows のパス (`C:\…`) も読み、`docs` の大文字小文字を区別しない (bash の版は `/` で始まらないパスを相対パスと読み、Windows では止めない) |
| `run-through-nudge.sh` | Rust に写して入れる | 小さい (文を返すだけ) |
| `pr-assignee-nudge.sh` | Rust に写して入れる | 小さい (コマンドの読み方の jq の式 1 つ)。Windows の会話で PR を作ったときに効く (PowerShell の tool で打った `gh pr create` にも) |
| `statusline-command.sh` | Rust に写して入れる | 毎回の表示に要る。cc-pages の 📄top は cc-pages が PATH にあるときだけ (手順 `cc-pages` が `%LOCALAPPDATA%\dotfiles\bin` に置く。[cc-pages](#cc-pages))。port は口の引数 `--cc-pages-port` (Linux は home-manager が script に焼き込む) |
| `xref-guard.sh`・`gist-guard.sh`・`install-iac-guard.sh` | Rust に写して入れる (`runner/src/hooks/guard/`。awk の lexer は `lex.rs` に 1 つ) | Windows の会話で public な repo へ push・PR を出す、gist に上げる、system へ install するときも止める。bash の版の試験 (`nix/tests/<名前>.test.sh`) をそのまま Rust の口にも流す。Windows だけの足し: `pwsh -Command`・`cmd /c` の中も読む。`wsl` の後ろの git push は押す commit を Windows から読めないので、押す先が private と分からなければ止める。install-iac-guard は winget・scoop・choco の install と PowerShell の module の install も止め、IaC の guard を外す口は無い (いつも止める) |
| repo の ref-review の skill の `scripts/` の `pr_gate` (repo の `.claude/settings.json` が `go -C … tool pr_gate` で起こす PR の関門。この repo なら `pjp-dotfiles-ref-review`) | Rust に写して入れる (hook `ref-review-gate`。`runner/src/hooks/ref_review/`) | repo の hook は、`go` が動かない PC では黙って通す。Go を入れていない Windows でも門が効くように、exe にも持つ (Go のある Windows では両方が動き、同じ印を見る)。Claude Code の project (`CLAUDE_PROJECT_DIR`) に `.claude/skills/*/scripts/cmd/pr_gate/main.go` (前の版の `scripts/pr_gate.py` も) と `SKILL.md` があれば効かせ、止めるもの・通すもの (包むコマンド・`bash -c`・`pwsh -Command`・heredoc・`cd` の先の repo・`REF_REVIEW_SKIP`・`--head` の branch)・印 (git の共通ディレクトリの下の `ref-review/<skill>/<SHA>.json`)・止める文の 1 文目は元と同じ (PowerShell の tool の文も、元と同じく sh の字句で読む)。印は同じ exe の CLI `ref-review mark` で付ける (止める文が tool ごとの打ち方を出す)。確かめられなかったとき (git が無いなど) は止めずに知らせる。元と食い違わないよう、試験 (`runner/tests/ref_review_gate.rs`) が元の sha256・定数の表を比べ、Linux の CI が同じ入力を元 (go で作った `pr_gate`) にも流して突き合わせる。元を写し直したら sha256 の試験が落ちるので、差分を見て写しも直す。Windows の agy・Codex にも入れる (下の agy・Codex の guard の表) |
| `public-vocab-guard.sh` | Rust に写して入れる (`runner/src/hooks/guard/vocab.rs`) | Windows の会話で public な repo へ出すとき (PowerShell の tool の `git push`・`gh pr create` なども) も、禁止語の一覧と検査の印を見て止める。検査の CLI も同じ exe に持つ (`dotfiles-claude.exe public-vocab check\|mark`。agy・Codex の会話は、hook の口の写し `dotfiles-agy.exe`・`dotfiles-codex.exe` で同じく打つ。hook も agy・Codex に入れる)。bash の版の試験を hook と CLI の口に流す。Windows だけの足し: 通す口は PowerShell では `$env:PJP_PUBLIC_VOCAB='skip';` の形。同じコマンドの前の方に読むだけと分からないコマンドがあると止める決まりで、PowerShell の cmdlet は読むだけと分かっているもの (`Get-ChildItem`・`Select-String`・`Test-Path` など) を数えない。`wsl` の後ろの git push・glab は出すものを Windows から読めないので、行き先が private と分からなければ止める。禁止語の一覧は `%USERPROFILE%\ghq\github.com\pollenjp\dotfiles-private\public-vocab\deny.txt` (`PJP_PUBLIC_VOCAB_DENY`・`DOTFILES_PRIVATE_DIR`・`ghq root` が先)、印は `%USERPROFILE%\.local\state\pjp-public-vocab\marks` |
| `video-offer-nudge.sh`・`lang-nudge.sh` | Rust に写して入れる (`runner/src/hooks/video_offer_nudge.rs`・`lang_nudge.rs`) | Windows の子 (`pjp child new --on local`) も spec・ADR・PR を書き、project を作り、依存を足す。bash の版の試験 (`nix/tests/<名前>.test.sh`) をそのまま Rust の口にも流す。Windows だけの足し: PowerShell の tool で打った `gh pr create` も、作り始め・依存を足すコマンドも読む (lang-nudge は PowerShell の書き方で読み、`cargo.exe`・`npm.cmd` も当てる)。Write のパスの `\` を `/` と読む。解説動画を聞かずに作り始める設定 (`~/.local/state/dotfiles/video-offer.json` の `autoStart`) を Windows で置く手順は無いので、いつも作るかを聞く側になる |
| `ntn-auth-nudge.sh` | Rust に写して入れる (`runner/src/hooks/ntn_auth_nudge.rs`) | Windows にも ntn (`windowsNtn`) と Notion の API キー (`PJP_NOTION_TOKEN_<名前>`) があり、Windows の会話も `pjp notion-profile ntn …` で包まずに ntn を打つと要らない ntn login を頼みうる。登録は PreToolUse・PostToolUse・PostToolUseFailure の `Bash\|PowerShell`。bash の版の試験 (`nix/tests/ntn-auth-nudge.test.sh`) をそのまま Rust の口にも流す。Windows だけの足し: PowerShell の tool のコマンドを PowerShell の書き方で読み (`ntn.exe` も素の ntn)、PowerShell の tool の出力の認証の失敗も読む。同じ会話で 1 回だけの印は `%USERPROFILE%\.local\state\pjp-ntn-auth-nudge` (`XDG_STATE_HOME` が先) |
| `nix-managed-guard.sh` | 入れない | `/nix/store` が無い。runner が置くのはコピー (変えると次の apply が衝突で知らせる) と clone への junction で、直し方は `CLAUDE.md` の冒頭に書いた |
| `op-reason-guard.sh` | 打つ前 (PreToolUse) の部分を、Windows の形で Rust に書き直して入れる (hook `op-guard`。`runner/src/hooks/guard/op.rs`。Claude Code・agy・Codex に) | Windows の `op` は op.exe そのもので、直に打つと 1Password の承認の画面に呼び手と理由が出ず、記録も残らない。Windows の op-reason (手順 `op-reason` が入れる `op-reason.exe`) は `op-reason --reason "<理由>" …` で呼べるので、`op`・`op.exe` (パスつき・大文字も。包むコマンド・`pwsh -Command`・`cmd /c`・Invoke-Expression・Start-Process の後ろも) を止めて打ち直させる。`wsl` の後ろは Linux と同じく `op.exe` だけを止める (WSL の `op` は op-reason の包み)。WSL から起こした Windows の program (`cmd`・`powershell`・`pwsh` と、名前が `.exe` で終わるもの) の中は Windows に戻るので、`op` も止める (WSL に入れた Linux の `pwsh` も Windows のものとみなして止める)。承認の要らない whoami・signout・--version・--help などは通す。止めた後に問いを出させる Post の部分 (Linux の拒否・時間切れの知らせ) は入れない |
| `footer-links-archive.sh` | 入れない | footer から溢れたリンクを cc-pages の会話のトップページへ残す Stop の hook。Windows にも cc-pages を入れる手順 (`cc-pages`) ができたが、hook (本体は node の script) を Windows に写すかは別に決める |
| op-reason の SSH の理由の hook (`op-reason.exe --hook claude`) | SSH の中継を使うホストだけ入れる (op-reason の exe を exec form で。Rust に写さない) | dotfiles の hook ではなく op-reason の機能。Linux も中継を使うマシンだけ登録する ([op-reason の SSH の理由の hook](#op-reason-の-ssh-の理由の-hook)) |
| `ssh-agent-notice.sh` | 入れない (前提が違う) | WSL の ssh は Windows の ssh.exe を包み、承認の画面がどこに出るかを知らせる hook。Windows の Claude の git は gh の HTTPS (`claude-env`) で SSH の鍵を使わず、Git Bash の ssh は 1Password の agent (Windows の named pipe) を使わない (git だけは `git-config` が書く `core.sshCommand` で Windows の OpenSSH の ssh を使う。[git の設定](#git-の設定))。承認の画面は、ユーザーが見ている Windows の画面に出る |

Windows の Antigravity (agy)・Codex CLI にも、上で Rust に写した hook のうち、そのエージェントに場面のあるものを、同じ Rust の判定に
エージェントごとの入出力の形を直す口 (`runner/src/hooks/agy.rs`・`codex.rs`) を挟んで入れる (判定は二重に持たない。Linux の入口の
`agy-hooks.sh`・`codex-hooks.sh` と同じ考え。Linux の CI が同じ入力で突き合わせる)。Windows の agy・Codex はシェルのコマンドを PowerShell で流すので、口はシェルの
コマンドを PowerShell の tool として guard と念押しに渡す (PowerShell の書き方で読む。Linux の口は Bash):

| guard | agy (`agy-hooks`) | Codex (`codex-hooks`) |
| --- | --- | --- |
| docs-guard | 入れる。PreToolUse (`write_file\|edit_file\|write_to_file\|replace_file_content\|multi_replace_file_content`) | 入れる。PreToolUse (編集の道具の名前と `apply_patch`)。`apply_patch` は patch (`tool_input.command`。版によって `input`・`patch`・`raw_input` の名でも来るので、この順に、空でない初めのものを読む) が触るファイル (`*** Add File:`・`*** Update File:`・`*** Delete File:`・`*** Move to:`) ごとに Write か Edit に直して流し、1 つでも止めれば止める。Codex の matcher は apply_patch を Edit・Write の名でも当てるので、その名で `file_path` が無く patch が来たときも同じに読む |
| xref-guard・gist-guard・install-iac-guard・public-vocab-guard・op-guard・ref-review-gate | 入れる。PreToolUse (`run_command`。gist-guard は MCP の gist の道具も)。`Cwd` (コマンドが走る dir) が在る dir なら、それを guard の cwd にする | 入れる。PreToolUse (シェルの名前。gist-guard は MCP の gist の道具も)。`tool_input.workdir` が在る dir なら、それを guard の cwd にする |

ref-review-gate は、cwd から上の repo の `.claude/skills/*/scripts/` の `pr_gate` を見る (agy・Codex の hook には `CLAUDE_PROJECT_DIR` が無い)。止める文の
印の付け方は、その口の exe (`dotfiles-agy.exe`・`dotfiles-codex.exe` の `ref-review mark`) で出る。

| 念押し | agy (`agy-hooks`) | Codex (`codex-hooks`) |
| --- | --- | --- |
| pr-assignee | 入れる。PostToolUse (`run_command`) の `agy-hook pr-assignee-nudge` が文を会話ごとの控え (`<artifactDirectoryPath>\scratch\dotfiles-nudge.jsonl`) に書き、PreInvocation の `agy-hook nudge-inject` が次のモデルの呼び出しの前に `injectSteps` の `systemMessage` で差し込む (agy の PostToolUse には文脈に文を差し込む口が無い) | 入れる。PostToolUse (シェルの matcher) の `codex-hook pr-assignee-nudge` が `additionalContext` を返す |
| run-through | 入れる。PostToolUse (`read_file|view_file`) の `agy-hook run-through-nudge` が、`%USERPROFILE%\.gemini\config\skills\<名前>\SKILL.md` を頭から読んだものを Skill に直して文を控えに書き、`nudge-inject` が差し込む (agy に Skill tool は無い。superpowers の skill は手順 `agy-superpowers` が配る) | 入れる。PostToolUse (シェルの matcher) の `codex-hook run-through-nudge` が、コマンドの中の `<Codex の置き場>\skills\<名前>\SKILL.md` ごとに Skill を作って文を返す (superpowers の skill は手順 `codex-superpowers` が配る) |
| video-offer | 入れる。PostToolUse (`run_command\|write_file\|write_to_file`) の `agy-hook video-offer-nudge` が、`gh pr create` の出力と、新しく作った write_file・write_to_file (Overwrite も Append も無い) を読んで文を控えに書き、`nudge-inject` が差し込む | 入れる。PostToolUse (シェルと `apply_patch\|Write\|Edit`) の `codex-hook video-offer-nudge` が、`gh pr create` の出力と、patch の `*** Add File:` で作ったファイルを読んで `additionalContext` を返す |
| lang | 入れる。PostToolUse (`run_command`) の `agy-hook lang-nudge` が、PreToolUse の入力として流して文を控えに書き、`nudge-inject` が差し込む (agy の PreToolUse には文を差し込む口が無いので、コマンドを打った後の知らせになる) | 入れる。PreToolUse (シェルの matcher) の `codex-hook lang-nudge` が `additionalContext` を返す |

skill の有る無しは、そのエージェントの skill の置き場 (`%USERPROFILE%\.gemini\config\skills`・`%CODEX_HOME%` か `%USERPROFILE%\.codex` の `skills`) で見る。

#### T3 Code の会話だけの設定

T3 Code (desktop app) の Claude の会話も、herdr-app のハブと同じ `~/.claude` (CLAUDE.md・skill・settings.json) を読む。T3 の会話だけに
足すもの (herdr-app を前提にした指示の読み替えと、skill の見え方) は、T3 の Launch arguments で Claude Code に渡す。ファイルは runner の
`claude-t3` が `%USERPROFILE%\.claude\t3\` に置く。Launch arguments は、T3 Code を dotfiles で入れたホスト (道具の switch `windowsT3Code`) では
`t3-code-settings` が T3 の settings.json に書き、ほかのホストは人が T3 に書く (経緯は dotfiles-private の ADR 090
(`docs/adr/090_win_claude_t3_launch_args_*`))。

| ファイル | 渡す引数 | 効き方 |
| --- | --- | --- |
| `settings.json` | `--settings` | T3 が読み、T3 自身の設定の下に重ねて渡す。flag settings なので user の `settings.json` より強く、`skillOverrides` は skill ごとに勝つ。herdr-app と hc のハブ・子の skill (`herdr-app`・`pjp-hc-hub`・`pjp-hc-hub-panel`・`pjp-hc-hub-panel-qa`・`pjp-pack-hc`・`pjp-hc-child`。T3 では hc のハブの panel を使わないので、hc の pack の入口 `pjp-pack-hc` も) を off、`pjp-t3-hub` (ほかの会話では `claude-skill-overrides` がいつも off にする) を on にする。`hc` は残す |
| `CLAUDE.t3.md` | `--append-system-prompt-file` | T3 の指示の後ろ (system prompt の末尾) に足す。`~/.claude/CLAUDE.md` は置き換えず、そのまま読まれる |

Launch arguments の文 (T3 の `%USERPROFILE%\.t3\userdata\settings.json` の `providerInstances.claudeAgent.config.launchArgs` に入る):

```text
--settings <ホーム>\.claude\t3\settings.json --append-system-prompt-file <ホーム>\.claude\t3\CLAUDE.t3.md
```

- `<ホーム>` は `%USERPROFILE%` の絶対パス。`claude-t3` の check・apply が、この PC のパスで同じ文を出す (パスに空白があれば `"` で囲む)
- `windowsT3Code` のホスト: `dotfiles apply` で、`t3-code-settings` (order 98) がこの文を `launchArgs` に書く。値ごと合わせるので、T3 の画面で
  変えても次の apply で戻る。書くのは `claude-t3` (order 50) の置いた 2 つのファイルがそろっているときだけで、そろっていなければ今の値を残し、
  ※ で知らせる (読めないファイルを渡すと、T3 はその会話の送信を失敗にする)。書いた後は T3 Code を開き直す (タスクトレイからも終える。
  [T3 Code](#t3-code) のほかの決めたキーと同じ)
- ほかのホスト: T3 の Settings → Providers → Claude → Launch arguments に、`claude-t3` が出した文を写して貼る。書くのは `dotfiles apply` で
  `claude-t3` がファイルを置いてから
- Launch arguments が変わった後と、`claude-t3` がファイルを置き直した後に効く時は、2 つのファイルで違う (`claude-t3` の check・apply も出す):
  - `settings.json` (`--settings`): claude の起動の flag なので、T3 の会話を開き直すと効く (開いている会話には効かない)
  - `CLAUDE.t3.md` (`--append-system-prompt-file`): T3 はターンごとにファイルを読み直して system prompt の後ろに足すが、Claude Code は会話の
    system prompt を最初の要求で記録し、resume でも次の compaction まで同じものを送る (claude の `systemPromptSnapshot` の既定)。そのため
    新しい会話から効く。今ある会話には、開き直しても次の compaction の後まで入らない
- 直すのは dotfiles の `win/claude-code/t3/` (置き先の写しを変えると、次の `dotfiles apply` が衝突として知らせる)
- 確かめるのは T3 の会話の skill の一覧 (herdr と hc のハブ・子の skill が無く、`pjp-t3-hub` がある)。herdr-app の会話の一覧には `pjp-t3-hub` が出ない
- T3 のハブ (`~/t3-hub`。[T3 Code のハブ](#t3-code-のハブ-t3-hub)) の子は、つないだ Linux の環境に T3 のスレッドとして立てる (`pjp child new` は使わない。手順は claude-skills の `pjp-t3-hub`)。`CLAUDE.t3.md` もその向きで書く

### claude-personal・claude-work

Claude Code のログインを個人と会社のアカウントで分けるコマンド (Linux の `claude-personal`・`claude-work` と同じ考え。nix/README.md の
「[Claude Code のアカウントを分ける](../nix/README.md#claude-code-のアカウントを分ける-claude-personal--claude-work)」)。**分かれるのはログインだけ**で、
CLAUDE.md・skill・hook・設定・履歴と auto memory は素の `claude` (`%USERPROFILE%\.claude`) と同じものが効く。runner の手順 `claude-accounts`
(order 99。Windows にしか無い手順) が用意する。on/off は道具の switch
`windowsClaudeAccounts` (グループ all なら既定で on、minimum では使うホストが書く。初回の apply で UAC の確認が出る) と `windowsClaudeCode` の両方
(経緯は dotfiles-private の ADR 081 (`docs/adr/081_win_claude_accounts_*`))。

| コマンド | 使う config dir | ログイン |
| --- | --- | --- |
| `claude` | `%USERPROFILE%\.claude` (今まで通り) | 今まで通り (Windows の素の claude は token を読まない。Linux は宣言 `dotfiles.claude.tokens.default` のあるホストで token) |
| `claude-personal` | `%USERPROFILE%\.claude-personal` | 個人のアカウント (初回に `/login`。ホストの値に `[claude.tokens.personal]` があれば `claude setup-token` の token。[後述](#既定のアカウントを-token-で起こす-personalwork)) |
| `claude-work` | `%USERPROFILE%\.claude-work` | 会社のアカウント (初回に `/login`。`[claude.tokens.work]` があれば token) |
| `claude-<名前>` (`claude-account add` で足したもの) | `%USERPROFILE%\.claude-<名前>` | subscription は初回に `/login`。token は `claude setup-token` の token ([後述](#token-のアカウント-windows)) |

```powershell
dotfiles check --steps claude-accounts     # 差を見る (何も書かない。UAC の確認も出さない)
dotfiles apply --steps claude-accounts     # 揃える (初回は UAC の確認が 1 回出る)
# 初めて PATH に足した後は、新しい PowerShell で (herdr-app の中の端末なら herdr-app を上げ直してから)
claude-work                                # 初回は /login で会社のアカウント。/status で config dir とアカウントを見る
```

`claude-accounts` が置くもの:

| 置くもの | 形 |
| --- | --- |
| `.claude-<名前>\settings.json`・`CLAUDE.md` | `~/.claude` へのファイルの symlink。ファイルの symlink は管理者の権限か開発者モードが要るので、足りないものを全部のアカウントのぶん集め、直に張れなければ **UAC の確認 1 回**でまとめて張る (昇格した cmd の `mklink`)。足りていれば確認は出ない |
| `.claude-<名前>\projects` | `~/.claude\projects` への junction (履歴と auto memory。権限は要らない) |
| `.claude-<名前>\skills\`・`agents\`・`commands\`・`rules\` | 実体の dir。`~/.claude\<種類>` の中身を 1 つずつ写す (dir は junction、ファイルは記録つきのコピー。記録は `%LOCALAPPDATA%\dotfiles\state\claude-accounts.deployed.json`)。skills はリンク・`pjp-*`・runner が書く `hc`・`herdr-app`・`op-reason` だけで、`synced`・`manifest.json` は写さない (Claude Code がアカウントごとに置く) |
| `.claude-<名前>\plugins\`・`.credentials.json`・`.claude.json` など | 実体。Claude Code が作る (この手順は触らない。`.claude.json` には、launcher が起こす前に初めての画面を済ませた印を入れることがある。下の launcher の行) |
| `%LOCALAPPDATA%\dotfiles\bin\claude-<名前>.exe`・`claude-account.exe` | runner の exe の写し (exe の名前で launcher・管理のコマンドとして動く)。置き場をユーザーの PATH の末尾に足す (`HKCU\Environment` の生の値に足す。値の型と、ほかの要素の `%VAR%` の書き方はそのまま) |

- launcher は `~/.claude-<名前>\settings.json` と `projects` が `~/.claude` の同じ名前へのリンクでなければ、Claude Code を起こさずに止まる (Claude Code は
  空の config dir に起動しただけで `projects\` などを実体で作り、runner がリンクを張れなくなる・履歴が分かれるため)。用意されていれば `ANTHROPIC_API_KEY`・
  `CLAUDE_CODE_OAUTH_TOKEN`・`ANTHROPIC_AUTH_TOKEN` (`/login` の資格情報より優先される env) を外し、`CLAUDE_CONFIG_DIR` を付けて PATH の
  `claude.exe` を起こし、その終了コードで終わる。exe なので PowerShell・Git Bash・cmd からも、`hc run` のように shell を通さない起こし方からも
  同じ名前で打てる
- launcher は起こす前に、`.claude-<名前>\.claude.json` に初めての画面 (色の選択・注意書き) を済ませた印 `hasCompletedOnboarding` を入れる
  (token のアカウントと、`/login` の資格情報 `.credentials.json` があるアカウントだけ。印が `true` なら書かない。ほかのキーと順は残す)。
  印が無いと、そのアカウントをその PC で初めて起こしたときに、共有の `settings.json` に `theme` があっても色の選択から聞かれるため。
  ログインしていない subscription のアカウントには入れない (印はオンボーディングのログインの段も飛ばすので、今までどおり色の選択と
  ログインを案内させる)。JSON として読めないなどで入れられなければ、1 行知らせて起こす。素の `claude` (`~/.claude.json`) は launcher を
  通らないので入れない。振る舞いは Linux と同じ (`nix/README.md` の「[初めての画面を省く](../nix/README.md#初めての画面を省く-hascompletedonboarding)」)
- Ctrl+C は Claude Code に任せる (launcher は Ctrl+C・Ctrl+Break を受け流すだけで、自分だけが落ちない)。launcher だけを外から止めると
  `claude.exe` は残る (端末を閉じれば両方終わる)
- 昇格する前に、`windowsAskReason` のホストでは ask-reason の窓を出して「続ける」を待つ (「やめる」・答えが無ければ昇格しない。
  [UAC の前の窓 (runner)](#uac-の前の窓-runner))
- UAC の確認を断った・出せない (SSH の会話・非対話) ときは、symlink の行だけを ⚠ にして、ほかは用意する。次の `dotfiles apply` でまた聞く。
  `check` と `apply --dry-run` は昇格しない。別の先を指す symlink は、昇格する前に外してから張り直す (断ると無いままになり、次の apply でまた聞く。
  外せなければ張らずに ⚠)
- **PATH に足しても、もう動いている process には効かない。** herdr-app とその中の端末・動いている Claude Code は古い PATH のままなので、
  初めて足した後は herdr-app を上げ直すか、新しい PowerShell で打つ
- launcher は runner の exe の写しなので、runner を作り直すと (clone を pull すると) `dotfiles check` が「書き直す」と出す。`dotfiles apply` で
  置き直す (会話の途中で動いている launcher は退けてから置き、退けたものは次に置くときに消す)
- アカウントごとに分かれるもの (Linux と同じ): `.claude.json` (repo ごとの「信頼する」の確認・MCP サーバーの設定・初めての画面を済ませた印)・↑ キーの入力履歴・
  巻き戻し・`plugins\`・`skills\synced\`。`claude-work` の会話の中で素の `claude` を打つと、`CLAUDE_CONFIG_DIR` が引き継がれて work で起動する
- `~/.claude` に skill や rule を足した・消したあと、薄い dir が追従するのは次の `dotfiles apply` から (rule などのファイルはコピーなので、
  中身が変わったときも同じ)
- Linux と違う所: settings.json と CLAUDE.md の symlink に管理者の権限が要る・projects は junction・rule などのファイルはリンクでなくコピー
  (ファイルの symlink にすると rule が増えるたびに UAC が要り、dir ごとの junction は Claude Code が実パスで見る所があるかを確かめていない)・
  plugin は入れない (Windows の settings.json に `enabledPlugins` が無い)・既定のアカウントの一覧は runner の中の固定 (`personal`・`work`。
  Linux の claude.nix と同じ。試験が突き合わせる)。足したアカウントは `claude-account` の登録 (下)
- 既定でも登録でもない名前の `claude-<名前>.exe` は起こさない (2。`claude-account add` を出す)

#### アカウントを足す (claude-account)

Linux の `claude-account` ([`nix/README.md`「アカウントを足す (claude-account)」](../nix/README.md#アカウントを足す-claude-account)) と同じ
サブコマンドと文。`claude-account.exe` は `claude-accounts` が launcher と一緒に置く runner の exe の写しで、PowerShell・Git Bash・cmd・
`hc run` から打てる (`dotfiles` 関数と違い、clone で cargo を流さない)。

```powershell
claude-account add token1 --mode token         # 登録・~/.claude-token1・claude-token1.exe を作り、token の置き方を出す (足りない symlink に UAC の確認が 1 回)
claude-account set-token token1                # token を見えない入力で入れる (DPAPI で暗号化して書く)
claude-account add sub2 --mode subscription    # /login で入るアカウント
claude-account list                            # 既定と登録のアカウントと、その状態
claude-account check token1                    # 0 = 使える / 1 = 用意が無い (stderr に手) / 2 = 知らない名前
claude-account check default                   # 素の claude (~/.claude) のログイン (~/.claude\.credentials.json の有る無し)
claude-account remove token1 [--purge]         # 登録と claude-token1.exe を消す (--purge なら ~/.claude-token1 と token のファイルと入れた時刻の控えも)
claude-account audit                           # token の置き場の宣言と、この PC の token・入れた時刻を値を見ずに並べる (後述)
claude-account help token [token1]             # token をこの PC とほかのマシンに置く手順
```

- 素の claude (`~/.claude`) は名前 `default` で扱う (`check default`・`list` の先頭の行)。Windows の素の claude は token を読まず `/login` で使うので、
  `set-token default` は 2。`add`・`remove` に `default` は使えない
- `set-token` は token を書いたあと、入れた時刻 (日本時間・秒まで) を `%USERPROFILE%\.local\state\claude-accounts\tokens.json` に控える (Linux と同じ形。
  値は置かない)。控えが読めない形なら、token を読む前に止まる

- 登録は**マシンごと** (`%USERPROFILE%\.config\claude-accounts\accounts.json`。Linux と同じ形)。Linux のマシンの子でも使うなら、そのマシンで
  add と set-token を打つ
- add は登録に書いたあと、手順 `claude-accounts` をそのアカウントのぶんだけ流す (dir・symlink・`claude-<名前>.exe`。足りない symlink は
  `dotfiles apply` と同じく、1 つ目を直に張ってみて落ちたら UAC の確認 1 回で張る)。UAC を断った・出せない (SSH の会話) ときは ⚠ を出して 1 で
  終わり、add の打ち直しか次の `dotfiles apply` でまた聞く
- `dotfiles apply` は、既定に加えて登録のアカウントの dir と launcher も保つ (launcher は runner の exe の写しなので、runner を作り直したら
  置き直す。Linux の link と違い、消えていれば置く)。登録が読めない形なら、既定だけを用意して ⚠。既定の `claude-personal`・`claude-work` は
  登録を読まないので、登録が壊れていても起きる (種類は宣言で決まる。[後述](#既定のアカウントを-token-で起こす-personalwork))
- `remove` は `claude-<名前>.exe` が動いている (会話が開いている) と消せないので、登録を変えずに 1 で止まる。閉じてから打ち直す。`--purge` は
  `~/.claude-<名前>` を、中の junction・symlink を辿らずに消す

#### token のアカウント (Windows)

| token のファイル `%USERPROFILE%\.config\claude-accounts\<名前>.env` の値 | 読み方 |
| --- | --- |
| DPAPI の暗号文 (`claude-account set-token` が書く) | System32 の `powershell.exe` で復号して渡す (既定。確認は出ない)。このユーザーとこの PC でだけ読める |
| `op://…` (1Password の参照) | 起こすたびに op-reason.exe (`--reason <理由> read <参照>`) で読む。1Password の承認と一緒に、理由と読む参照の窓が出る。op-reason.exe が無ければ op.exe に落とさずに止まる |
| token そのもの (手で書いた平文) | そのまま渡し、`set-token` で入れ直す (DPAPI) よう 1 行出す |

- ファイルの形・止まる行・token が無いときの忠告は Linux と同じ ([`nix/README.md`「token のアカウント」](../nix/README.md#token-のアカウント))
- `set-token` は Windows PowerShell の `Read-Host -AsSecureString` (パイプなら stdin の 1 行) で読み、形を確かめて (空・`op://`・token の形で
  ないものは書かない)、`ConvertFrom-SecureString` の暗号文だけを書く。平文は PowerShell の中だけにある。DPAPI の暗号文は、ほかのユーザー・
  ほかの PC・ディスクの写しでは読めない (同じユーザーの process は読める)
- **Git Bash (mintty) では `set-token` を打たない。** 見えない入力にできない (打った token が画面に出る) ので、読まずに止まる。PowerShell・
  Windows Terminal で打つか、`winpty claude-account set-token <名前>` で打つ。パイプ (`… | claude-account set-token <名前>`) はどこでも使える
- 復号と set-token の PowerShell は System32 の Windows PowerShell 5.1 で、受け継いだ `PSModulePath` を外して起こす (pwsh 7 から打っても
  `ConvertTo-SecureString` を読めるように)
- op-reason.exe は PATH か `%LOCALAPPDATA%\Programs\op-reason` (runner の `op-reason` が `Install-OpReason` で入れる所) から探す。Smart App Control に
  止められるマシンの PowerShell の入口への回り道は、まだ無い (`set-token` でこの PC に置く)
- token の会話の注意 (Remote Control・connector・`/login`・`auth status`・env を出さない) と、シークレットの決まりの例外・漏れたときは Linux と同じ

#### claude の token の置き場の宣言 (`[claude.tokens]`)

`claude setup-token` の token (1 年有効) をこの PC のどのアカウントに置いたかを、ホストの値に書く (Linux の `dotfiles.claude.tokens` と同じ名前と形。
[`nix/README.md`「claude の token の置き場を宣言する」](../nix/README.md#claude-の-token-の置き場を宣言する-dotfilesclaudetokens))。値 (token) は書かない。
設計は dotfiles-private の ADR 123 (`docs/adr/123_claude_token_watch_*`)。

```toml
[claude.tokens.alt]                                # claude-account add alt --mode token で足したアカウント
label = "alt"                                      # token の呼び名。同じ token を置いたホスト・アカウントで同じにする。書かなければアカウントの名前
item = "op://<vault の ID>/<項目の ID>/<欄の ID>"   # 元の token の 1Password の参照。欄まで書く。分かるまで書かない (null)
```

| キー | 値 |
| --- | --- |
| `tokens` の下の名前 | アカウントの名前 (claude-account の名前と同じ形。英小文字・数字で始め、英小文字・数字・`-` と `_` だけで 32 字まで。`account`・`selector` は使えない)。既定の名前 (`personal`・`work`) は、その既定のアカウントを token で起こすスイッチを兼ねる ([後述](#既定のアカウントを-token-で起こす-personalwork))。素の claude の `default` は書けない (Windows の素の claude は token を読まない) |
| `label` | token の呼び名 (英小文字・数字で始め、英小文字・数字・`.`・`-`・`_` だけで 64 字まで)。書かなければアカウントの名前 |
| `item` | 元の token を置いた 1Password の参照。欄まで書く: `op://<vault の ID>/<項目の ID>/<欄の ID>` (セクションがあれば `op://<vault>/<項目>/<セクション>/<欄>`)。書かなければ null |

次のときは runner が止まる (終了コード 2): 名前の形が違う・`default`・表でない値・知らないキー・`label` の形が違う・`item` が欄まで書いた `op://` の参照でない
(値そのものを書いたときも)。止める文には、規則に合わない名前・`label`・`item`・知らないキーの字を出さない (名前は数だけ。Nix の
`nix/lib/claude-tokens.nix` と同じ見方に、Nix では型が見るものと `default` を足したもの)。

手順 `claude-tokens` (order 99。`windowsClaudeAccounts` と `windowsClaudeCode` のホスト) は、check・dry-run・apply のたびに
`%USERPROFILE%\.local\state\dotfiles\claude-tokens.json` を宣言に揃える (Linux と同じ中身。宣言が無くても `{"accounts":{}}`。check と dry-run は書かない)。
token のファイルは見ない。このファイルを読むのは `claude-account audit` と、既定のアカウントの種類を決める launcher・`claude-account`
([後述](#既定のアカウントを-token-で起こす-personalwork))。

```powershell
dotfiles check --steps claude-tokens      # claude-tokens.json が宣言と同じかを見る (何も書かない)
dotfiles apply --steps claude-tokens      # 書く
claude-account audit                      # 棚卸し (下)
```

`claude-account audit` は、宣言と、この PC の登録の token のアカウント・token のファイル・入れた時刻の控えを和にして、アカウントごとに置き方・ACL・入れた時刻と
経った日数を値を見ずに並べ、判定を出す。表・判定・終了コード (0 = 手を入れるものが無い / 1 = ある / 2 = 宣言・登録・控えを読めない) は Linux と同じ
([`nix/README.md`「棚卸し (claude-account audit)」](../nix/README.md#棚卸し-claude-account-audit))。Windows で違うのは次だけ:

- 頭の行のホストは `<PC の名前> (Windows)`
- 置き方は `ローカル (DPAPI)`・`ローカル (平文)`・`1Password`・`無い`・`空`・`形が違う`。平文は直す (`claude-account set-token <名前>` で入れ直すと DPAPI の
  暗号文になる)
- 権限の列は mode でなく ACL の要約 (`ACL 本人だけ`・`ACL SYSTEM・Administrators・本人`・`ACL 広い`・読めなければ `?`)。DPAPI と平文の token の
  ファイルを、本人・SYSTEM・Administrators のほかも読める・ACL を読めないなら直す。読み方と「広い」の数え方は手順 `notion-tokens` と同じ
  (PowerShell の `Get-Acl`。runner は ACL を書き換えない)
- 宣言の無い token の置き場の宣言漏れは、`[claude.tokens.<名前>]` に足すよう出す。素の claude の `default.env` があれば宣言漏れ (Windows の素の
  claude は読まない)

#### GitHub の token の置き場の宣言 (`[github.tokens]`)

1Password に置いた GitHub の token (PAT) をこの PC へ配布する (`pjp token-push`) ため、ホストの値に宣言を書く (Linux の `dotfiles.github.tokens` と同じ名前と形。[`nix/README.md`「GitHub の token の置き場を宣言する」](../nix/README.md#github-の-token-の置き場を宣言する-dotfilesgithubtokens))。値 (token) は書かない。ドットを含むホスト名は TOML のキーとして引用符で囲む。

```toml
[github.tokens."github.com"]
account = "bot-user"                                # GitHub ユーザー名 (必須)
label = "bot-user"                                  # token の呼び名 (省略時は account を小文字化した値)
item = "op://<vault の ID>/<項目の ID>/<欄の ID>"   # 元の token の 1Password の参照。欄まで書く。省略時は null
```

- 検証規則とエラー文の秘匿 (生の token を書いても出力しない) は Linux の `nix/lib/github-tokens.nix` と同じ (`tests/claude_parity.rs` で突き合わせる)
- 手順 `github-tokens` (order 99。常に有効) が `%USERPROFILE%\.local\state\dotfiles\github-tokens.json` を宣言に揃える (宣言が無くても `{"hosts":{}}`。check と dry-run は書かない)

```powershell
dotfiles check --steps github-tokens      # github-tokens.json が宣言と同じかを見る (何も書かない)
dotfiles apply --steps github-tokens      # 書く
```
- 既定のアカウント (`personal`・`work`) は Linux と同じく、宣言があれば token のアカウントとして並べる ([後述](#既定のアカウントを-token-で起こす-personalwork))。
  宣言の無い既定のアカウントの token のファイルは宣言漏れで、`remove` でなくファイルを消す手を出す (この PC の claude-account はその token を読まず、
  `set-token` も断るので、入れる・回す手と平文の直し方は出さない)

```text
claude-account audit: EXAMPLE-PC (Windows) (2026-11-28 21:00 JST・入れてから 330 日を超えたら回す)
宣言: ~/.local/state/dotfiles/claude-tokens.json (1 件)
控え: ~/.local/state/claude-accounts/tokens.json (1 件)

| アカウント | 呼び名 | 1Password の参照 | 置き方 | 権限 | 入れた時刻 | 日数 | 判定 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| alt | alt | - | ローカル (DPAPI) | ACL 本人だけ | 2026-11-18 21:00 | 10 | ok |

呼び名が同じ行は、ほかのホストの同じ呼び名の行とも同じ token。回すときは、その全部のホストで貼り直す。
判定: ok 1・回す 0・入れる 0・直す 0・宣言漏れ 0
```

#### 既定のアカウントを token で起こす (personal・work)

ホストの値に既定のアカウント (`personal`・`work`) の宣言 `[claude.tokens.<名前>]` を書いて `dotfiles apply` した PC では、そのアカウントが token の
アカウントになる (Linux の宣言 `dotfiles.claude.tokens.<名前>` と同じ決まり。[`nix/README.md`「既定のアカウントを token で起こす」](../nix/README.md#既定のアカウントを-token-で起こす-personalwork))。
`claude-<名前>` が `%USERPROFILE%\.config\claude-accounts\<名前>.env` の token で起き (読み方は [token のアカウント](#token-のアカウント-windows) と同じ。
DPAPI の暗号文・`op://`)、`%USERPROFILE%\.claude-<名前>` は今までどおり手順 `claude-accounts` が作る (`claude-account add` は要らない・打っても断る)。
宣言の無い PC の既定のアカウントは今までどおり subscription (`/login`)。設計は dotfiles-private の ADR 150 (`docs/adr/150_win_default_account_token_*`)。

```toml
[claude.tokens.personal]                           # 既定のアカウント claude-personal を token で起こす
item = "op://<vault の ID>/<項目の ID>/<欄の ID>"   # 元の token の 1Password の参照 (pjp token-push が読む。分かるまで書かない)
```

- 宣言の有る無しは、手順 `claude-tokens` が宣言から書く `%USERPROFILE%\.local\state\dotfiles\claude-tokens.json` で決まる。launcher (`claude-<名前>.exe`)
  と `claude-account` は使うたびにこのファイルを読み、名前があれば token のアカウントとして扱う (Linux は switch のときに claude-account の package に
  埋める)。`list` の種類の列が `token` で、`check`・`set-token`・`audit` も token のアカウントとして扱う。`pjp token-push` は `list` の種類で流すかを
  決めるので、宣言に `item` があればそのまま流せる
- ホストの値に宣言を書いただけでは効かない。`dotfiles apply` (手順 `claude-tokens`) で `claude-tokens.json` を書き直してから効く (dotfiles-private の
  ホストの値なら、先に `dotfiles --self-update` で clone を進める)
- token が無いと置き方を、形が違うとわけと直し方を出して、`claude-<名前>` は Claude Code を起こさずに止まる (`/login` に黙って落とさない)
- `claude-tokens.json` が読めない形なら、既定のアカウントの launcher・`check`・`set-token` は止まり (どちらの認証で起こすかを決められない)、`list` は
  種類を `?` と出す。`dotfiles apply --steps claude-tokens` で書き直す。登録のアカウントは宣言を読まない
- `remove` で既定のアカウントは消せない。token をやめるなら宣言を外して `dotfiles apply` し、`%USERPROFILE%\.config\claude-accounts\<名前>.env` を消す
  (残すと、棚卸しが宣言漏れと出す)
- 前に `/login` していたアカウントを宣言で token にしても、`%USERPROFILE%\.claude-<名前>\.credentials.json` は残る。token
  (`CLAUDE_CODE_OAUTH_TOKEN`) は `/login` の資格情報より先に効く。宣言を外して `dotfiles apply` すれば `/login` に戻る
- 動いている `claude-<名前>` の会話は、起こしたときの認証のまま続く。launcher は起こすたびに宣言と token のファイルを読むので、次に起こしたものから
  token で起きる
- 素の `claude` (`default`) は今までどおり宣言できない (Windows の素の claude は token を読まない)

使い始める (宣言して `dotfiles apply` した後、その PC の PowerShell か Windows Terminal で。token はブラウザのある端末で、そのアカウントの Claude の
アカウントで `claude setup-token` を打って出す):

```powershell
claude-account list                   # personal の種類が token
claude-account set-token personal     # 見えない入力で token を貼る
claude-account check personal         # 0 なら使える (値は出さない)
claude-personal                       # token で起きる
```

- この PC が Windows のハブで、宣言に `item` があれば、`set-token` の代わりに `pjp token-push --host local --label <呼び名>` でも入る
  (`--host` で絞らないと、同じ呼び名を宣言した全ホストに入れ直し、入れた時刻がどれもいまになる。棚卸しの回すまでの日数が狂う)

#### 既に ~/.claude-<名前> があるとき

`$env:CLAUDE_CONFIG_DIR = "$HOME\.claude-work"; claude` のように先に起動していると、Claude Code が `settings.json` や `projects\` を実体で作って
いる。runner は実体を上書きせず (⚠ で知らせる)、launcher も「リンクではありません」と言って起動しない。片付けてから流し直す。

```powershell
$d = "$HOME\.claude-work"                         # claude-personal なら .claude-personal
Get-Content "$d\settings.json"                    # 残したい設定は ~/.claude\settings.json へ移す
Remove-Item "$d\settings.json"
(Get-Item "$d\projects").LinkType                 # 空 (実体) のときだけ次の 2 行を打つ
robocopy "$d\projects" "$HOME\.claude\projects" /E /XC /XN /XO /R:1 /W:1   # ~/.claude\projects へ寄せる (同じ名前のファイルは上書きしない)
if ($LASTEXITCODE -lt 8) { Rename-Item "$d\projects" projects.bak }        # 消さずに退ける (robocopy が落ちたら退けない)
dotfiles apply --steps claude-accounts
```

同じ名前で中身の違うファイル (`memory\*.md` など) は写さないので、`projects.bak` に残る。`~/.claude\projects` の同じ名前のものと見比べ、
要るものを移してから `projects.bak` を消す (`cmd /c rmdir /s /q "$d\projects.bak"`)。ログイン (`.credentials.json`・`.claude.json`) と `plugins\` は
そのまま残してよい (`/login` し直さなくてよい)。`CLAUDE.md` が実体のときも、
中身を見てから消す (共通の指示は dotfiles の `nix/files/agents/INSTRUCTIONS.md` に書く)。

#### switch を外したとき

`windowsClaudeAccounts = false` にしても、作ったものは消さない (runner が見なくなるだけ)。外すなら:

- `%LOCALAPPDATA%\dotfiles\bin\claude-*.exe` (`claude-account.exe` も) を消し、ユーザーの PATH から `%LOCALAPPDATA%\dotfiles\bin` を外す
  (`rundll32 sysdm.cpl,EditEnvironmentVariables` の「ユーザー環境変数」の Path)。`agent-selector.exe` は手順 `agent-selector` のもの
  (`windowsClaudeCode`・`windowsAgy`・`windowsCodex` のいずれかで on。[agent-selector (c / cs / a / x)](#agent-selector-c--cs--a--x)) なので、使い続けるなら残し、PATH も外さない
- `~/.claude-<名前>` を消すと、そのアカウントのログインも消える。中の junction は `cmd /c rmdir` で外し (先は消えない)、Windows PowerShell 5.1 の
  `Remove-Item -Recurse` を junction に打たない (先の中身まで消すことがある)

### agent-selector (c / cs / a / x)

単一バイナリ `agent-selector.exe` と、PowerShell の function・略語 (`c`・`cs`・`claude-selector` = `agent-selector claude`、`a`・`agy-selector` = `agent-selector agy`、`x`・`codex-selector` = `agent-selector codex`) は、組み立てるコマンド行をいつも見せ、コマンド / アカウント・effort・モデル・権限等を矢印キーで選んで Claude Code・Antigravity CLI・Codex CLI を起こす。Linux と同じ crate (`nix/pkgs/agent-selector`) の同じ画面で、選べるもの・既定・キーは nix/README.md の「[コマンドと option を矢印キーで選んで起こす (agent-selector)](../nix/README.md#コマンドと-option-を矢印キーで選んで起こす-agent-selector)」と同じ。設計は dotfiles-private の ADR 132 (`docs/adr/132_agent_selector_*`。前身は ADR 087・116・131) と、effort・model の既定を値にした ADR 143 (`docs/adr/143_*`)。

```powershell
dotfiles check --steps agent-selector          # 写しと印・bin の一致と旧ファイルの残りを見る (落とさず・cargo を打たない)
dotfiles apply --dry-run --steps agent-selector # 落とす URL・作る cargo・写すファイル・消す旧ファイルを出す
dotfiles apply --steps agent-selector          # Release から落として (無ければ cargo で作って) 置き、旧ファイルを掃除する
# 初めて PATH に足した後は、新しい PowerShell で (herdr-app の中の端末なら herdr-app を上げ直してから)
agent-selector --version                       # agent-selector <版> と key=<key>
c                                              # claude (cs・claude-selector も同じ)
a                                              # agy (agy-selector も同じ。as は作らない)
x                                              # codex (codex-selector も同じ)
```

- runner の手順 `agent-selector` (order 99。Windows にしか無い手順。on/off は `windowsClaudeCode` か `windowsAgy` か `windowsCodex`) が、clone の HEAD の `nix/pkgs/agent-selector` の git の tree の hash (`key`) に合う GitHub の Release から `agent-selector-windows-x86_64.zip` と `.sha256` を落とし (第 1 段 `agent-selector-<key の頭 12 字>`、404 時は `<clone>/VERSION` の公式 Release `v<VERSION>` へフォールバック)、sha256 と `agent-selector.exe --version` の `key=<key>` を確かめて `%LOCALAPPDATA%\dotfiles\agent-selector\<key>\` (新しい方から 3 つを残す) に印 (`verified`) とともに写し、`%LOCALAPPDATA%\dotfiles\bin\agent-selector.exe` に置いてユーザーの PATH の末尾に足す (動いていれば退けてから置く)。cargo / Build Tools の無い minimum の PC でもそのまま入る (`pjp-tools` と共通の `release_bin::sync`)
- Release が無い (404)・届かないときは、cargo があれば `nix/pkgs/agent-selector` で `cargo build --release --locked` (`RUSTUP_TOOLCHAIN` は `nix/pkgs/agent-selector/rust-toolchain.toml` の版、`AGENT_SELECTOR_KEY=<key>`) で作って写しに入れて置き、cargo が無ければ直し方を出して止まる。sha256・key が合わない Release は cargo があっても使わずに止まる。`nix/pkgs/agent-selector` に commit していない変更があるときは写しを使わず cargo で作って bin に直に置く (`AGENT_SELECTOR_KEY` は外す)
- 既存ホストに残っている旧 `%LOCALAPPDATA%\dotfiles\bin\claude-selector.exe`・`%LOCALAPPDATA%\dotfiles\state\claude-selector.built.json`・旧 cargo build 方式の `%LOCALAPPDATA%\dotfiles\state\agent-selector.built.json` は、`agent-selector.exe` の配置に成功したあとに `apply` で掃除する (配置に失敗したときは旧ファイルを残す)
- 公開 (CI) の仕組みは `pjp-tools` と同じ (`.github/workflows/agent-selector-release.yml` と共通 script `.github/scripts/bin-release-publish.sh --id agent-selector`、共通台帳 `.github/release-artifacts.json`、C ランタイム静的リンク、`dumpbin /dependents`・`--version`・`--help` 煙試験、attestation、`gh attestation verify agent-selector-windows-x86_64.zip -R pollenjp/dotfiles`)。公開の gate は repo の変数 `AGENT_SELECTOR_PUBLISH` (`true`) または main での手動の実行 (`publish`)。最初の Release は手動の実行で作り、PC で確かめてから変数を入れる (`gh variable set AGENT_SELECTOR_PUBLISH --body true -R pollenjp/dotfiles`)
- selector が自分で起こすとき (下の「history に入れる」の function を通さないとき・Windows PowerShell 5.1 など) は、選んだ `claude.exe`・`claude-<名前>.exe`・`agy-git.exe`・`agy.exe`・`codex-git.exe`・`codex.exe` を子 process で起こして待ち、その終了コードで終わる。Ctrl+C は子プロセスに任せ、agent-selector は受け流すだけで、自分だけが先に落ちない。選ぶ画面の Esc・Ctrl+C は何も起こさずに 130 で終わる
- 見せるコマンド行は PowerShell の書き方で囲む (`'質問 です'`)。PowerShell の function (下) に渡す 1 行も同じ字で、一重引用符 (`'` と、PowerShell が同じに読む `‘` `’` `‚` `‛`) は 2 つ重ね、`-` で始まり `.` か `:` を含む語・数に見える語も囲む (PowerShell は裸の `-m=gpt-5.4` を `-m=gpt-5` と `.4` に割る)
- **history に入れる**: `c`・`a`・`x` などが呼ぶ `agent-selector` は `win/powershell/dotfiles.ps1` の function で、PSReadLine のある対話の PowerShell では `agent-selector.exe` に `--emit-line <一時ファイル>` を付けて呼ぶ。selector は起こさず、組み立てた 1 行を書いて 0 で終わり、function がそれを PSReadLine の history に入れて (`AddToHistory`) から `Invoke-Expression` で打つ (上矢印で同じ組をそのまま打ち直せる。`$LASTEXITCODE` は打ったコマンドのもの)。このときコマンドは PowerShell が直に起こすので、Ctrl+C は PowerShell と起こしたコマンドが扱う (selector は挟まらない)
  - 改行 (LF) を含む行は history に入れる (PSReadLine は行末の `` ` `` で継いで 1 項目のまま読み戻す)。CR を含む行は history に入れずに打つ (読み戻すときに CR で割れる)。呼んだ行 (`c`、略語を広げた `agent-selector claude`) も history に残る (PSReadLine に history の項目を消す口が無い)
  - やめた (Esc・Ctrl+C。130)・端末でないなど selector が 0 で終わらなければ、何も打たず history にも入れない (`$LASTEXITCODE` は selector のもの)
  - PSReadLine を読み込んでいない PowerShell (script・CI) と、外のコマンドへ引数を Legacy の形で渡す PowerShell (Windows PowerShell 5.1・7.3 より前・`$PSNativeCommandArgumentPassing` が `Legacy`) では、function は `agent-selector.exe` を直に呼び、今どおり selector が起こす (Legacy では 1 行の中の `"` が消え、打ち直すと selector が渡したのと違う引数になる)。1 行に書き表せない引数 (`--%` など) があるときも、selector が history に入れずに起こす
  - 1 行の最初の語 (`claude-<名前>` など) は PowerShell が PATH (と PATHEXT) で引く。同じ名前の `.ps1`・`.cmd` が PATH の前の方にあると、selector が選んだ `.exe` でなくそちらが起きる (手で打ったときと同じ)
  - fish・bash の同じ function は nix/README.md の「[コマンドと option を矢印キーで選んで起こす (agent-selector)](../nix/README.md#コマンドと-option-を矢印キーで選んで起こす-agent-selector)」。試験は `win/powershell/dotfiles.Tests.ps1` (偽の selector で分岐を見る) と、crate の `tests/shell_line.rs` (1 行を本物の pwsh に読ませる。CI の win-runner が windows-latest で流す)。設計は dotfiles-private の ADR 137 (`docs/adr/137_agent_selector_shell_history_*`)
- `selector` は claude のアカウント名に使えない (`claude-account add selector` は断る)

### pjp-ghq-pull (ghq の repo をまとめて最新にする)

単一バイナリ `pjp-ghq-pull.exe` は、ghq の repo を org・repo 単位の木で選び、選んだ repo の既定 branch を `fetch --prune` と fast-forward で最新にする TUI。Linux と同じ crate (`nix/pkgs/pjp-ghq-pull`) の同じ画面で、選べるもの・問い・キーは nix/README.md の「[ghq の repo をまとめて最新にする (pjp-ghq-pull)](../nix/README.md#ghq-の-repo-をまとめて最新にする-pjp-ghq-pull)」と同じ。ghq は手順 `ghq` が入れたもの ([ghq・fzf](#ghqfzf)) を PATH から使う。設計は dotfiles-private の ADR 138 (`docs/adr/138_*`)。

```powershell
dotfiles check --steps pjp-ghq-pull            # 写しと印・bin の一致を見る (落とさず・cargo を打たない)
dotfiles apply --dry-run --steps pjp-ghq-pull  # 落とす URL・作る cargo・写すファイルを出す
dotfiles apply --steps pjp-ghq-pull            # Release から落として (無ければ cargo で作って) 置く
# 初めて PATH に足した後は、新しい PowerShell で (herdr-app の中の端末なら herdr-app を上げ直してから)
pjp-ghq-pull --version                         # pjp-ghq-pull <版> と key=<key>
pjp-ghq-pull                                   # 選ぶ画面を開く (端末で起こす)
pjp-ghq-pull --root $env:TEMP\ghq-try          # 試すときは ~\ghq でなく、一時の ghq root に向ける
```

- runner の手順 `pjp-ghq-pull` (order 99。Windows にしか無い手順。いつも on (Linux も全ホストに入れる)) が、clone の HEAD の `nix/pkgs/pjp-ghq-pull` の git の tree の hash (`key`) に合う GitHub の Release から `pjp-ghq-pull-windows-x86_64.zip` と `.sha256` を落とし (第 1 段 `pjp-ghq-pull-<key の頭 12 字>`、404 時は `<clone>/VERSION` の公式 Release `v<VERSION>` へフォールバック)、sha256 と `pjp-ghq-pull.exe --version` の `key=<key>` を確かめて `%LOCALAPPDATA%\dotfiles\pjp-ghq-pull\<key>\` (新しい方から 3 つを残す) に印 (`verified`) とともに写し、`%LOCALAPPDATA%\dotfiles\bin\pjp-ghq-pull.exe` に置いてユーザーの PATH の末尾に足す (動いていれば退けてから置く)。cargo / Build Tools の無い minimum の PC でもそのまま入る (`pjp-tools`・`agent-selector` と共通の `release_bin::sync`)
- Release が無い (404)・届かないときは、cargo があれば `nix/pkgs/pjp-ghq-pull` で `cargo build --release --locked` (`RUSTUP_TOOLCHAIN` は `nix/pkgs/pjp-ghq-pull/rust-toolchain.toml` の版、`PJP_GHQ_PULL_KEY=<key>`) で作って写しに入れて置き、cargo が無ければ直し方を出して止まる。sha256・key が合わない Release は cargo があっても使わずに止まる。`nix/pkgs/pjp-ghq-pull` に commit していない変更があるときは写しを使わず cargo で作って bin に直に置く (`PJP_GHQ_PULL_KEY` は外す)
- 公開 (CI) の仕組みは `agent-selector` と同じ (`.github/workflows/pjp-ghq-pull-release.yml` と共通 script `.github/scripts/bin-release-publish.sh --id pjp-ghq-pull`、共通台帳 `.github/release-artifacts.json`、C ランタイム静的リンク、`dumpbin /dependents`・`--version`・`--help` 煙試験、attestation、`gh attestation verify pjp-ghq-pull-windows-x86_64.zip -R pollenjp/dotfiles`)。置くのは Windows x86_64 の zip だけ (Linux は Nix が全ホストで作る)。公開の gate は repo の変数 `PJP_GHQ_PULL_PUBLISH` (`true`) または main での手動の実行 (`publish`)。最初の Release は手動の実行で作り、PC で確かめてから変数を入れる (`gh variable set PJP_GHQ_PULL_PUBLISH --body true -R pollenjp/dotfiles`)。crate の Windows の clippy と test は CI の `win-runner` が流す
- Linux と違うところ:
  - git は窓の無い別の console (`CREATE_NO_WINDOW`) で起こす (pjp-ghq-pull の端末を git・ssh に渡さない。Linux の新しい session に当たる)。fetch が時間切れになると、git を入れた Job Object ごと (ssh・git-remote-https などの孫も) 止める。Linux の SIGTERM のような穏やかな止め方は無いので、git が一時ファイル (`.git/objects/pack/tmp_pack_*` など) を残すことがある (次の fetch・`git gc` が片付ける)
  - 前回の選択は `%USERPROFILE%\.local\state\pjp-ghq-pull\deselected` (`XDG_STATE_HOME` があればその下)。HOME の環境変数があればそちらを使う
  - gitViaGh の状態ファイル (`~/.local/state/dotfiles/git-via-gh.json`) は runner の手順 `git-gh` が書く (`windowsGh` が on、または `[agents] gitViaGh = true` のホストで `enable: true`)。`enable: true` のホストでは引数なしで `git gh` (`%LOCALAPPDATA%\dotfiles\bin\git-gh.exe`) で fetch し、1 回だけ SSH (素の git) で通すなら `--no-via-gh` を付ける (`enable: false` のホストでは `--via-gh` で `git gh` に切り替えられる。[git-gh](#git-gh-gh-の資格情報で-github-へ通す))

### git の設定

WSL の home-manager の `programs.git` (`nix/home/modules/git.nix`) と同じ中身の git の設定を、Windows の `%USERPROFILE%\.config\git\` に置く手順
`git-config`。Windows にしか無い手順で、`dotfiles apply` が流す (ホストの値は要る)。どの OS でも同じにする値
(名前とメール・pollenjp-sub の名前とメール・alias・core など・ignore) は `nix/home/modules/git.toml` にだけ書き、git.nix と runner が同じファイルを読む
(経緯は dotfiles-private の ADR 066 (`docs/adr/066_win_git_config_*`))。

```powershell
dotfiles check --steps git-config                  # 差を見る (何も書かない)
dotfiles apply --dry-run                           # することを出す
dotfiles apply                                     # 揃える
git config --list --show-origin --show-scope       # どのファイルのどの値が効いているか
```

| 置くもの | 中身 |
| --- | --- |
| `config` | git.toml の `[settings]`・`[user]` (`gitIdentity` が true のとき)・`[filter "lfs"]`・`core.sshCommand` (下の表) を home-manager と同じ形 (節とキーは名前の順) で並べ、`gitIdentity` なら後ろに owner ごとの `[includeIf "gitdir/i:~/ghq/github.com/<owner>/"]` |
| `config.<owner>` | owner (今は pollenjp-sub) の `[user]`。上の includeIf が読む (`gitIdentity` のときだけ) |
| `ignore` | git.toml の `ignores` (git が既定で読む全体の ignore) |

WSL と違うもの:

| もの | WSL | Windows | わけ |
| --- | --- | --- | --- |
| 1Password の署名 (`commit.gpgSign`・`tag.gpgSign`・`[gpg]`) | `onePassword.enable` のホストで書く | 書かない | Windows には入れない (Claude の commit は `claude-env` の env で無署名) |
| delta (`pager.<diff・log・show・blame>`・`interactive.diffFilter`・`[delta]`) | 書く | 書かない | Windows に delta が無い |
| `[filter "lfs"]` の git-lfs | `/nix/store` のパス | PATH の `git-lfs` | Git for Windows に同梱 (system の設定にも同じ 4 つがある) |
| pollenjp-sub の includeIf の条件 | `gitdir:~/workdir/github.com/pollenjp-sub` | `gitdir/i:~/ghq/github.com/pollenjp-sub/` | Windows の ghq の root は `%USERPROFILE%\ghq`。末尾の `/` でその下の repo に当て、`/i` で大文字小文字を区別しない。WSL の条件は旧い ghq の root (`~/workdir`) の写しで末尾に `/` が無く、今は何にも当たらない (WSL のふるまいは変えていない) |
| ignore の `.direnv/` | direnv の module が足す | 足さない | Windows に direnv が無い |
| `core.sshCommand` | 書かない | Windows の OpenSSH の `ssh.exe`。`%ProgramFiles%\OpenSSH\ssh.exe` (`Install-OpenSSH` が winget で入れる版) があればそれ、無ければ `%SystemRoot%\System32\OpenSSH\ssh.exe` (Windows の機能の版) を、`'C:/Program Files/OpenSSH/ssh.exe'` の形 (`/` 区切りで `'…'` に囲む。git は値を shell で起こす) で書く。どちらも無ければ書かずに ⚠ で知らせる (無い exe を書くと ssh の remote が全部起こせなくなる) | 無いと git は Git for Windows 付属の MSYS の ssh (`C:\Program Files\Git\usr\bin\ssh.exe`) を使う。MSYS の ssh は Windows の named pipe の agent (1Password の `\\.\pipe\openssh-ssh-agent`・op-reason の中継 `\\.\pipe\op-reason-ssh-agent`) に届かず、`ssh-add -l` では鍵が見えるのに `git pull` (`git@github.com:…` の remote) が `Permission denied (publickey)` で落ちる。中継を使わないホスト (`opReasonSshRelay` が off) にも書く。git.toml には書けない (Linux の git に効かせない。書けば runner が止まる) |
| credential helper | 書かない | 書かない | bootstrap が gh に書かせない決まりと、`claude-env` が settings.json の env に足す組を壊さない |

- 置き方は `CLAUDE.md` と同じ記録つきのコピー (`%LOCALAPPDATA%\dotfiles\state\git-config.deployed.json`)。git.toml が変われば `dotfiles apply` で書き直す。
  Windows 側で変わった・記録の無い違う中身は衝突で飛ばして ⚠ で知らせる (dotfiles の git.toml へ取り込むか、`dotfiles apply --steps git-config --force` で
  上書き)。書かなくなったファイル (`gitIdentity` を外したときの `config.<owner>`) は、中身が記録どおりなら消す
- `~/.gitconfig` が無いと、`git config --global` (gh の `auth setup-git` なども) はここの `config` に書き、次の `dotfiles check` が衝突で知らせる。Windows だけの
  設定は `~/.gitconfig` に書く (`git config --file "$HOME\.gitconfig" <キー> <値>`)。git は `~/.config/git/config` の後に `~/.gitconfig` を読むので同じキーは
  `~/.gitconfig` が勝ち、`~/.gitconfig` があれば `git config --global` もそこへ書く。`~/.gitconfig` がある間は、締めの表の ※ にそう添える
- 入れたての Windows 11 には Windows の機能の版 (`System32\OpenSSH`) が既定で入っていて、winget の版は同じ apply の手順 `openssh` (order 96。
  `windowsOpenssh` が on のホストだけ。off のホストは Windows の機能の版のまま) が後から入れる。そこで apply は、`openssh` の後に、置いた `config` (記録どおりのもの) の `core.sshCommand` が今選ぶ `ssh.exe` と違えば `git-config` をもう一度
  流す (見出しに「(openssh の後に流し直す)」と出て、締めの表の git-config の行は「openssh の後に流し直した: 」の行に置き換わる)。入れたての Windows でも
  1 回の apply で揃う。順は 50 のまま (ハブを作る `hc-hub` (60) の `pjp hub init` の commit を、ここで書く名前とメールにする。ADR 066)。check と dry-run は
  流し直さないので、Windows の機能の版を選んだときは、その行に「apply の手順 openssh (96) が winget の版を入れた後に書き直す」と添える
- `core.sshCommand` を書くようになる前に置いた `config` も、中身が記録どおりなら次の `dotfiles apply` で書き換わる (衝突にならない)。`OpenSSH` を後から入れた・
  消したときも同じく書き換える。Claude Code の会話の git は `claude-env` の env (`GIT_CONFIG_*`) で GitHub の ssh の URL を https に読み替えるので、GitHub
  には ssh を使わない (この値に左右されない。GitHub の外の ssh の remote にはこの値が効く)
- `gitIdentity` が false のホスト (自社・客先) には名前もメールも書かない (WSL と同じ。git は commit の前に止まる)。そのホストで使う名前とメールは `~/.gitconfig` に書く
- `core.autocrlf = false` が Git for Windows の system の `true` より先に効く (WSL と同じく、取り出すときに LF を CRLF にしない)。repo に `core.autocrlf` を
  書いていない既にある clone のうち、作業ツリーが CRLF で取り出されたものは、触ったファイルが変わったように見えることがある (`git ls-files --eol` の
  `i/lf w/crlf` の行)。その repo に `git config core.autocrlf true` を書けば今までどおり。bootstrap の clone は repo に `false` を書いてある
- git は `XDG_CONFIG_HOME` があれば `%XDG_CONFIG_HOME%\git\config` を、無ければ `$HOME\.config\git\config` を読む。どちらかの環境変数で git が別の場所を
  読むなら ⚠ で知らせる (ここに置いた設定は効かない)

### git-gh (gh の資格情報で GitHub へ通す)

Linux の `nix/pkgs/git-gh` と `nix/home/modules/agents.nix` (`git-via-gh.json`) に当たる手順 `git-gh` (order 50、いつも on)。
`~/.gitconfig` や repo の `origin` URL を書き換えずに、GitHub との通信だけを gh の資格情報 (HTTPS) に向けて git を呼べるようにする。

```powershell
dotfiles check --steps git-gh                  # 差を見る (何も書かない)
dotfiles apply --steps git-gh                  # git-gh.exe の配置・PATH 追加・git-via-gh.json の書き出し
git gh fetch --prune                           # GitHub への通信だけ gh の HTTPS で実行 (新しい PowerShell から)
```

- `%LOCALAPPDATA%\dotfiles\bin\git-gh.exe` (runner の exe の写し) を置き、置き場をユーザーの PATH に足す。Git for Windows は `git gh <コマンド>` を PATH の `git-gh.exe` として呼ぶ
- 振る舞いは Linux の `nix/pkgs/git-gh` と同じ:
  - `gh` が PATH に無ければ案内を出して終了コード 127、`gh auth token --hostname github.com` が失敗すれば `gh auth login --web -h github.com -p https -s workflow` の案内と gh の stderr を出して終了コード 1 で止める
  - `git` を 4 組の `-c` (`credential.https://github.com.helper=`・`url.https://github.com/.insteadOf=git@github.com:`・`url.https://github.com/.insteadOf=ssh://git@github.com/`・`credential.https://github.com.helper=!'<gh>' auth git-credential`) と `GCM_INTERACTIVE=never` 付きで起動し、引数と終了コードをそのまま透過する
- あわせて `%USERPROFILE%\.local\state\dotfiles\git-via-gh.json` (`{"enable":true}` / `{"enable":false}`) を書き出す。`enable` の値は `[agents] gitViaGh` の明示値、未指定時は道具 `windowsGh` の値に従う (`minimum` で gh を使わない PC は `false`、`almost`・`all` や `windowsGh = true` の PC は `true`)。`pjp-ghq-pull` と `dotfiles.ps1` の fetch 系略語がこのファイルを読む

### herdr-app の mod

dotfiles の自作の herdr-app の mod (`herdr-app/mods/<名前>/`) を、herdr-app の home の `mods\<名前>\` に置く手順 `herdr-app-mods`。
`dotfiles apply` が流す (ホストの値は要る。on/off は herdr-app を入れる手順と同じ `windowsHerdr`)。Linux の herdr-app には、同じ決まりを
setup の手順 `bootstrap-herdr-app` が置く (ホストのファイルで `dotfiles.herdrApp.mods.enable` を明示したホストだけ。
[`nix/README.md`](../nix/README.md#herdr-app-linux-のキーと-mod))。経緯は dotfiles-private の ADR 068 (`docs/adr/068_win_herdr_app_mods_*`)。

```powershell
dotfiles check --steps herdr-app-mods             # 差を見る (何も書かない)
dotfiles apply --dry-run --steps herdr-app-mods   # することを出す
dotfiles apply --steps herdr-app-mods             # 置く
```

| mod | 置くファイル | 中身 |
| --- | --- | --- |
| `pjp-hub-panel` | `main.js`・`questions-pane.js`・`merge-step.js`・`step-choices.js`・`send-check.js`・`work-task.js`・`memo-item.js`・`pick-recommended.js`・`inline-code.js`・`panel-check.js`・`panel-schema.js`・`mod.json`・`ring.svg`・`copy.svg` | ハブの Claude がユーザーに見せる panel。ハブの端末の横のペインに、質問 (選んで送る)・チケット・進み具合・PR・外部タスク (`kind: "task"` / `"issue"`。媒体名札 `source`・拡張ステータス色・`done` 上書き・ID コピー。計算は `work-task.js`) の木 (チケットの下に進み具合の段と PR を 1 段下げて並べる。`answer` のある段は押してハブへ送れる)・ユーザーの問いへの答え (Q&A。問いごとに開け閉めし、項目ごとに消す印を付けられる)・会話メモ (`type: "memo"`。値コピー・安全なローカルパス開く/フォルダ・個別 `×`・補足 `detail` トグル。計算は `memo-item.js`)・状況の説明 (markdown。絵だけの行で項目の下に小さな絵も)・進み具合 (段の並び)・チケットと PR の一覧・図 (SVG と、その上に重ねる動き: 一方向に流れる点・点滅する枠・行って戻る点・文字) を出す。work の段・子・一言を持つ行 (ticket・task・pr・item すべて)・flow の段を持つ行・一覧の一言を持つ行は、どれもトグル (`▸`・`▾`) で開け閉めできる。済んだもの (work・flow・tickets・prs の済んだ行・done の段・`done: true` の節) は、消さずに小さな字で出し (済んだ行の ID・題・label は薄い色)、畳める行と節は初めから畳む。閉じた節・畳める行・Q&A の項目・メモの `detail` つき項目は、panel.json を書き換えても (`version` を替えても) 閉じたままで、閉じたまま中身が変わると頭の行に 🔔 を出し (開くと消える)、開け閉めはペインを開き直しても残る (panel.json の隣の `panel.view.json`)。子のトグルを持つトグルの頭の行と上の帯にいつも出ている英語のボタン (`Expand [all] [1 level]`・`Collapse [all] [1 level]`) で、入れ子ごと・直下の層だけ (上の帯は節だけ) を開く・閉じる。開いた節・Q&A やメモの項目・畳める行の題は、下へ送っても中身が残る間は一覧の上端に貼り付く (入れ子は親の題の下に段で並び、貼り付いた題でも畳む・×・ID を写す・開け閉めのボタンが効く)。チケット・外部タスクの行の ID の右のボタンで、ID だけをクリップボードへ写せる。題 (問い・節・Q&A の項目・メモの label/非 URL 値・木の行) と本文の字はドラッグで選べ、選んで離すとクリップボードへ写る (端末の `copy_on_select` と同じ。押すと開け閉めする題も、ドラッグなら開け閉めしない)。props の `role` で「まとめ」(状況) と「問い」の 2 つのペインに分けて開け、問いのペインは送信すると自分で閉じる。答えの欄の「全部推奨」を押すと、推奨の選択肢を持つ問いごとに推奨 (2 つ以上あれば先頭) を選ぶ (推奨の無い問いの選びは変えず、送りはしない。計算は `pick-recommended.js`)。まとめのペインは、問いがあって同じ tab に問いのペインが無いときだけ頭に「問い N 件」と「開く」を出し、押すとハブの端末を割って問いのペインを開く (計算は `questions-pane.js`。試験は `herdr-app/pjp-hub-panel.test.mjs`)。図はペインの幅に合わせて縮め・大きくし、クリックすると大きく見る小窓で開く。答えは問いごとに 1 行にし、改行で区切って `hc send` で送り、送った文がハブの端末の入力欄に残っていれば Enter だけを 2 回まで入れ直す (計算は `send-check.js`。`pjp child send` と同じ見分け) (「入力欄に入れる」はクリップボードから貼る)。markdown の文と図の説明のインラインコードのうち、herdr-app 0.1.20 を落とす形 (中身が `! ` などの約物と空白か、空白で始まるもの) は、頭の約物だけの囲みと残りの囲みに分けて渡す (計算は `inline-code.js`)。上の行の `−`・`+` で panel の文字だけを上げ下げでき、大きさは herdr-app を上げ直しても残る。props・panel.json の形・図の置き場所と大きさ・文字の大きさ・罠の正本は `main.js` の頭のコメント |
| `pjp-prefix` | `main.js`・`mod.json` | 旧 herdr の prefix (`Ctrl+K`) の小窓。keys.json の `Ctrl+K` が開き、次の 1 キーで分割・タブ・worktree などの命令を流して閉じる ([次節](#herdr-app-のキー))。キーの一覧と命令の正本は `main.js` の頭のコメントと `BINDINGS` |
| `pjp-worktree-remove` | `main.js`・`mod.json` | prefix の後の `d` と `Ctrl+Q` が開く確かめの小窓 (window)。今の space の端末と worktree 配下の Claude Code 裏セッションを全部止め、終わるのを待ってから space を閉じて worktree を消す (試験は `herdr-app/pjp-worktree-remove.test.mjs`。[次節](#herdr-app-のキー))。止める端末・裏セッション・待つ上限・やり直し・残ったフォルダの扱いの正本は `main.js` の頭のコメント |
| `pjp-convo-tree` | `main.js`・`marks.js`・`mod.json` | 左のサイドパネルの「ConvTree」タブ (layout pjp-main の stack `sidebar-lists` の一番左の子。layout に置くのは `herdr-app-pjp-spaces`)。ハブの会話の space から、そのペイン・会話が立てた子の space とそのペインを入れ子にし、どの会話にも入らない space は下の畳んだ節に出す (`pjp.role=mq-worker` 専用の space は MQ タブ専任とし「その他」から除く)。agent を抜けた端末には、最後に動いていた agent を半透明で残す (hc の label `pjp.agent.last`)。`marks.js` は `pjp-spaces` の `marks.js` の写し ([ConvTree](#convtree-pjp-convo-tree))。木の決まりと見た目の正本は `main.js` の頭のコメント |
| `pjp-mq-sidebar` | `main.js`・`mod.json` | 左のサイドパネルの「MQ」タブ (layout pjp-main の stack `sidebar-lists` の 2 番目の子。layout に置くのは `herdr-app-pjp-spaces`)。`pjp mq status --json` のキュー状態と、`pjp.role=mq-worker` の space・ペインを稼働中／完了残置で区別して合成表示し、安全な操作 (`pause`・`resume`・`flush`・`tick`・`prune` と完了済みワーカーの `×`) を直接実行する ([MQ サイドバー](#mq-サイドバー-pjp-mq-sidebar))。決まりの正本は `main.js` の頭のコメント |
| `pjp-attention-tray` | `main.js`・`attention.js`・`mod.json` | 左のサイドパネル下部 (`sidebar-attention`、`sidebar-lists` 直下・`sidebar-footer` 直上) に全タブ共通で出す「要判断」トレイ (layout に置くのは `herdr-app-pjp-spaces`、0 件自動非表示と自動/手動高さのリサイズは常時マウントの `pjp-sidebar-tabs` と `pjp.attention.height` で協調制御)。全会話横断で検知した項目を上段「MQ 要判断」と下段「会話の要判断」の 2 ブロックへ分離して独立スクロールし、トレイ上端とブロック間境界のドラッグで高さ・占有率を起動中に変更できる (`attention.js` は `pjp-sidebar-tabs` に同じ写しを置く。[要判断トレイ](#要判断トレイ-pjp-attention-tray)) |
| `pjp-nav-history` | `main.js`・`history.js`・`mod.json` | `work` 末尾の既存 8px 余白 `work-bottom` (旧版 main は `work` 末尾 0px) に透明・無枠のブロック (`nav-history`) として常駐配置する Space 単位の履歴ナビゲーション (layout に置くのは `herdr-app-pjp-spaces`)。サイドバー完全非表示 (`Ctrl+Shift+B`) 時も見た目変化 0px のままウィンドウ全体でマウスサイドボタン (`back` / `forward`) を受け、`space.select` で連続して戻る・進むできる (`nextCommand()` の `back` / `forward` も受付、最大 100 件を `localStorage` 永続化、削除済み Space 自動スキップ。[履歴ナビゲーション](#履歴ナビゲーション-pjp-nav-history)) |
| `pjp-sidebar-tabs` | `main.js`・`attention.js`・`mod.json`・`tree.svg`・`mq.svg`・`spaces.svg`・`agents.svg` | 左のサイドパネルの ConvTree・MQ・Spaces・Agents を切り替える、上端のアイコンのタブ (layout pjp-main の stack `sidebar-lists` の header。layout に置くのは `herdr-app-pjp-spaces`)。`Ctrl+Alt+←→` の命令 (`pjp-sidebar-tabs.prev`・`.next`) を受けて出ているタブの左右へ送り、`Ctrl+Alt+↑↓` (`root-prev`・`root-next`) と `Alt+↑↓` (`item-prev`・`item-next`) を ConvTree 表示中のみ `pjp-convo-tree` へ委譲し、別タブ表示中は `space.prev/next`・`agent.prev/next` へ回す。選んでいるタブはアイコン + 名前、ほかはアイコンだけで、Agents のタブに blocked の agent 数、MQ のタブに要対応件数の赤い印を出す。あわせて要判断トレイ (`sidebar-attention`) の自動表示/非表示・高さ伸縮 (ユーザー手動高さ `pjp.attention.height` を尊重) と、`pjp mq status --json` の軽量スナップショット共有を担う。Agents を出していない間は、agents の一覧の順 (`agent.next` の順) を代わりに渡す ([サイドパネルのタブ](#サイドパネルのタブ-pjp-sidebar-tabs))。herdr-app の決まりと見た目の正本は `main.js` の頭のコメント |

- `herdr-app/mods/pjp-spaces/` (ハブの mod) はこの手順では配らない。置くのは `herdr-app-pjp-spaces` で、`herdrHub` のホストだけ (`windowsHerdr`
  だけのホストには置かない。[herdr-app の印 (pjp-spaces)](#herdr-app-の印-pjp-spaces))
- herdr-app の home は `HERDR_APP_HOME` → `%XDG_CONFIG_HOME%\herdr-app` → `%USERPROFILE%\.config\herdr-app` の順に決める (`Install-HerdrApp.ps1` の
  置き場所と同じ)。どれにしたかは手順の出力の頭に出る
- 置き方は `CLAUDE.md` と同じ記録つきのコピー (`%LOCALAPPDATA%\dotfiles\state\herdr-app-mods.deployed.json`)。手で置いた同じ中身は引き取り (記録だけ
  作る)、Windows 側で変わった・記録の無い違う中身は衝突で飛ばして ⚠ で知らせる (dotfiles の `herdr-app/mods/` へ取り込むか、
  `dotfiles apply --steps herdr-app-mods --force` で上書き)。repo から消したファイルは、中身が記録どおりなら消す。repo から mod を丸ごと消しても、
  置き先の mod のフォルダ (herdr-app が書いたファイルが残る) は消さないので、要らなければ手で消す
- herdr-app は mod のフォルダを見張っていて、ファイルを保存すると mod を読み直す (herdr-app が書くファイルと、名前が `.` で始まるものは除く)。
  clone を pull したら `dotfiles apply` で配り直す
- herdr-app (gpui-shell) は mod を読むと、`gpui-kit.d.ts` (約 800 KB。gpui-kit を import するディレクトリごとに毎回書き直す) と `jsconfig.json` (無ければ
  1 度だけ書き、その後は書き直さない) を mod のフォルダに書く。runner はどちらもどの深さでも配らず、置き先のものにも触らない。repo にも入れない
  (`herdr-app/mods/.gitignore`。Windows の mod のフォルダから写し戻すときに混ざらないように)。名前が `.` で始まるもの (エディタの設定など) も配らない
- 置き先の mod のフォルダがリンク (手でつないだ場所) なら、その mod には触らない。home のほかの場所 (下の図の置き場など) にも触らない
- mod は Windows で確かめたバイト列のまま repo に置く (`.gitattributes` の `-text`。commit でも取り出しでも改行を変えない)
- mod を直すときは、Windows の置き先で直して `herdr-app check <mod のフォルダ>` で確かめてから `herdr-app/mods/<名前>/` に写し戻し、PR を出す (merge の
  後に pull して `dotfiles apply` を流すと、中身が揃って記録だけが変わる)。Windows の `herdr-app check` は素で打つと何も出ないので、終了コードと出力を
  受けて見る:

```powershell
$mod = Join-Path $HOME '.config\herdr-app\mods\pjp-hub-panel'   # 確かめる mod のフォルダ (HERDR_APP_HOME を置いていれば、その下)
$p = Start-Process herdr-app -ArgumentList ('check "{0}"' -f $mod) -NoNewWindow -Wait -PassThru `
    -RedirectStandardOutput "$env:TEMP\herdr-app-check.out" -RedirectStandardError "$env:TEMP\herdr-app-check.err"
$p.ExitCode; Get-Content "$env:TEMP\herdr-app-check.out", "$env:TEMP\herdr-app-check.err"   # 0 と「check passed」。落ちたらわけが出る
```

- ほかの herdr-app の命令 (`status`・`ls`・`do …`・`shot`) も、PowerShell では出力を pipeline の次のコマンドへ流して待つ (`herdr-app status | Out-String`・
  `herdr-app status | ConvertFrom-Json`・`$r = (herdr-app do … | Out-String).Trim()` の後で `$LASTEXITCODE`・`herdr-app shot <png> | Out-Null`)。herdr-app.exe は
  GUI の exe (PE の subsystem が 2) で、PowerShell は GUI の exe を、出力を pipeline に流すときにだけ終わりまで待つ。行に単独で打つ・
  `$x = (herdr-app …)`・`$null = herdr-app …` は待たずに次へ進み、出力は空・`$LASTEXITCODE` は前のコマンドの値のままで、herdr-app は後から書こうと
  して `failed printing to stdout: … (os error 232)` で panic する (2026-11-18。herdr-app 0.1.15・pwsh 7)。`check` は上の `Start-Process -Wait` の形でよい

ハブの panel (`pjp-hub-panel`) の使い方 (ハブの Claude がすること。手順の正本は dotfiles の skill pjp-hc-hub の `references/panel.md`):

ハブの Claude は、まとめのペインを会話の一発目に `pjp hub panel open --scratchpad '<会話の scratchpad の絶対パス>'` の 1 手で開く
(pjp-tools の道具が、初めの panel.json (正本) を書いて出し、下の split と swap を打ち、キーボードを戻し、控えと label `pjp.panel` を書く。開いていれば
開かない)。ハブが書くのは正本 (`<scratchpad>\hub-panel\panel.json` と図の `fig\`) だけで、書くたびに `pjp hub panel push --scratchpad '<…>'` で出す:
道具が確かめ (誤りがあれば出さない)、mod のペインが読む写し (`hub-panel\herdr-app\panel.json`。図は下の `pjp-hub-panel-media\push\` へ写す) と
cc-pages の会話のトップに出す (出し忘れはターンの終わりの hook が出し直す)。下の props の file は、その写しのパス。開かないまま会話を進めると、ハブの雛形の hook (`pjp mark hook prompt`・`stop`) が開くコマンドを知らせる。問いのペインは
`pjp hub panel questions --scratchpad '<…>' --open` で開き、答えを受けたら `--close` で閉じる (道具が hc の doc herdr-app から問いのペインを
引くので、ユーザーがまとめの「開く」で開いたペインも数える。控えの `questions` も道具が合わせる)。下は道具が中で打つ herdr-app の命令:

```powershell
# 会話の scratchpad に panel.json を書き、まとめのペインを開く。split は right と down だけなので、ハブの端末を right に split してまとめの
# ペインを開き、pane.swap でハブの端末の左へ移す ([まとめ 1/2 | ハブの端末 1/2])。出力の pane (まとめのペインの ID) を控える
# (PowerShell 7.3 以降。Windows PowerShell 5.1 は外のコマンドに渡す引数の中の " を落とす)。ユーザーが見ている tab では split がキーボードを
# 新しいペインへ移すので、split のたびに pane.focus で前のペインへ戻す (下の箇条)
herdr-app do pane.split '{"direction":"right","pane":"<ハブの端末のペイン>","mod":"pjp-hub-panel","props":{"file":"<panel.json の絶対パス>","terminal":"<答えを送る端末>","role":"summary"}}' | Out-String
herdr-app do pane.swap '{"pane":"<まとめのペイン>","target":"<ハブの端末のペイン>"}' | Out-String
# 問いを出すとき: panel.json に questions を書き、ハブの端末を right に split して問いのペインを開く ([まとめ 1/2 | ハブの端末 1/4 | 問い 1/4])。
# 出力の pane (問いのペインの ID) を控える
herdr-app do pane.split '{"direction":"right","pane":"<ハブの端末のペイン>","mod":"pjp-hub-panel","props":{"file":"<panel.json の絶対パス>","terminal":"<答えを送る端末>","role":"questions"}}' | Out-String
# 答えを受けたとき・問いを取り下げるとき: 問いのペインが残っていれば、控えた ID で閉じる (JSON でなく --pane <ID> の形。pane を省かない)
herdr-app do pane.close --pane '<問いのペイン>' | Out-String
```

- 並び: ふだんは [まとめ | ハブの端末] の 1:1。問いのペインはハブの端末の右に開き ([まとめ 1/2 | ハブの端末 1/4 | 問い 1/4])、問いのペインが
  閉じると、その幅は左隣のハブの端末へ戻って 1:1 に戻る。herdr-app (0.1.15) は閉じたペインの幅を左隣のペインへ渡すので、問いのペインを
  端末の左に置くと (split してから swap)、閉じた幅がまとめへ行き [まとめ 3/4 | ハブの端末 1/4] になる (2026-11-18 にハブの tab で試した)
- `pane.swap` は 2 つのペインの場所だけを替え、キーボードは動かさない (mod のペインでも `{ "ok": true }` で返る)。`pane.split` は、ユーザーが
  見ている tab ではキーボードを新しいペインへ移すので、道具は split の後に `pane.focus` でハブの端末へ戻す
- `role` は `summary` (まとめ: title・updated・sections だけ)・`questions` (問い: questions だけ。空なら「問いはありません」) のどちらか。省くと
  role を足す前と同じく、問いと状況を 1 つのペインに出す。どの role のペインも、開いたときに自分からはキーボードを取らない
- 問いがあるときの答えの欄は、上の行 (題・更新の時刻 | 文字の大きさの組) のすぐ下に出す。欄の 1 行目がわけの字と、右寄せの「全部推奨」「入力欄に入れる」
  「送信」(右上)、その下が答えの文。その下の問いの一覧だけがスクロールする。herdr-app の通知 (toast) は窓の右下に出るので、ペインの下端に置くと問いのペインの「送信」と重なる
- 「全部推奨」は、推奨 (`recommended`。「推奨」の札が付く) の選択肢を持つ問いごとに、その選択肢 (2 つ以上あれば先頭) を選ぶ。推奨の無い問いの選びは変えず、
  送りも「入力欄に入れる」もしない (答えの文を見てから「送信」か Enter で送る)。わけの字に「推奨を N 件選んだ」と、推奨の無い問いがあれば
  その数と札 (`Q2` など) を出し、キーボードは選択肢を押したときと同じく panel に取る (続けて Enter で送れる)。推奨の選択肢が 1 つも無いときと、
  送っている間は押せない (薄く出す)
- 問いのペインは、「送信」(ペインの Enter も) で送れたら自分を閉じ、ユーザーがその時にハブの端末のある tab を見ていれば、キーボードをハブの端末
  (`terminal`) へ戻す (別の space・tab を見ていれば戻さない。`pane.focus` は端末のある space へ画面を移すので、ユーザーを引き戻さない)。mod は自分のペインの ID を
  知る手段が無いので、送信の頭で、この panel がキーボードを持つとき (handle の `is_focused()`) にキーボードのあるペインを控え、それが端末を持たない
  `pjp-hub-panel` (写しの `pjp-hub-panel-<何か>` も) のペインだと確かめられたときだけ閉じる。確かめられなければ閉じずに「送った (閉じるのはハブ)」と
  出す。そのときと、「入力欄に入れる」で入れたとき・端末で直に答えたときは問いのペインが残るので、ハブは答えを受けたら `pjp hub panel questions … --close` で閉じる
- まとめのペインは、panel.json の `questions` があり、ハブの端末と同じ tab にこの mod のペインがまとめ 1 つしか無い (問いのペインが無い) ときだけ、上の行の
  すぐ下に「問い N 件」と「開く」を出す (ハブが問いを書いて問いのペインを開き忘れた・割るのに失敗した・ユーザーが閉じたときに、ユーザーが自分で開ける)。
  自動では開かない。押すと、ハブと同じく `pane.split` でハブの端末の右に role `questions` で開き、キーボードが新しいペインへ動いたら前のペインへ戻す。
  `panes()` は mod のペインの props を返さないので、問いのペインがあるかはペインの数で見る。開いたペインの ID はファイルに書かず、ハブは doc から引く。
  ハブの端末のペインが無い (端末をしまった) ときは「開けない: <わけ>」を薄く出す
- `pane.close` は `--pane <ID>` の形で打つ (JSON を引用符で包んで渡したら効かなかった)。`pane` なしで打たない。今キーボードのあるペインを閉じ、それが
  端末のペインならその端末が終わる (ハブの端末なら会話ごと終わる)。閉じる前に `herdr-app ls | Out-String` で、その ID が端末の行に出ていないことを確かめる (panel の
  ペインは ls に出ない。出ていれば端末のペイン)
- panel の文字の大きさは、どの role のペインでも上の行 (題・更新の時刻の行) の `− <今の %> +` で変える。1 回で 10% ずつ、70%〜200%。% を押すと既定 (100%) に
  戻る。100% は前の固定の大きさ (本文 13px など) の 1.2 倍で、字と札・ボタンの大きさが同じ倍率で変わり、カードの余白と図 (ペインの幅に合わせる) は変わら
  ない。`− % +` の組はいつも 100% の大きさで右上に留まる (押してもボタンが動かない)。大きさは herdr-app の shared の `pjp-hub-panel.textPercent` (整数の %) に
  残るので、どの space の panel も、後から開いた問いのペインも同じ大きさで出て、herdr-app を上げ直しても残る。変わるのは panel の文字だけで、アプリの zoom
  (`settings.json` の `zoom`・`Ctrl+=` などのキー) と端末・ほかの mod は変わらない。ペインが狭いときは、題と更新の時刻、答えの欄のボタンが折り返す
- panel は panel.json を読み直すたびに、欄の決まり (`panel-schema.js`。正は `nix/pkgs/pjp-tools/crates/pjp-panel-schema/panel.schema.json`。
  計算は `panel-check.js`) に照らし、要る欄が無い・型が違う・知らない type の節 (誤り) と、決まりに無い欄 (警告。mod は読まずに捨てる) を、
  panel の頭に `⚠ <誤り|警告> <欄の場所>: <わけ>` で 3 行まで出す (残りは数だけ)。ハブは書くたびに `pjp hub panel push` で同じ
  検査をし (誤りがあれば写しにせずに終了コード 1。panel には前の版が残る)、確かめ忘れはハブの雛形の Stop の hook (`pjp mark hook stop`) が 1 回だけ
  ターンを続けさせて知らせる
- panel は panel.json のフォルダを見張って読み直す。答えは問いの順に 1 つ 1 行にし、改行でつなぐ。「送信」かペインの Enter では、mod が `hc send`
  を 1 回打って答えをハブの端末へ送る (hc が 1 回で貼り、Enter も押す)。クリップボードは使わず、フォーカスも動かさない (別の space にいても画面が戻らない。
  問いのペインが閉じた後にキーボードを戻すのは、上の箇条のとおりハブの端末のある tab を見ているときだけ)。
  端末の外 (herdr-app) から打つ `hc send` なので、届く文に `<hc from=…>` の札は付かない。複数行の答えが Claude Code の入力欄に 1 つの入力として入るのは、
  hc が bracketed paste で貼ることを当てにしている。`terminal.paste` で貼ってから `hc keys` で Enter を押す形にしないのは、`terminal.paste` が端末への
  人の入力に数えられ、`hc keys` が 3 秒の静けさを待つので、Enter が遅れるため
- エージェントが人を待っている (status が `blocked`。許可・問いの画面) 端末には、`hc send` が打たずに断る (終了コード 9)。panel はわけを出して止まる
  (ほかのわけで断られたら hc の error の message を出す)。人がハブの端末に打ちかけの文を残していると、`hc send` はそれが送られるか消されるまで待つ
  (人の最後のキーから最長 60 秒)。hc は最後の Enter (か Ctrl+C・Ctrl+U) の後に押された字を、画面によらず打ちかけと数えるので、確かめの画面にキーで
  答えた後などは、入力欄が空でも待つ。送るのが 4 秒を超えたら、panel はわけと手 (入力欄の文を送るか消す。空ならハブの端末で Enter を 1 回押す) を出す。
  herdr-app は 30 秒で hc を止めるので、それより長く待つと panel は「届いたか分からない」とわけを出して止まる (打つ前に止めたら hc は打たない。
  打った後に止めたら届いている)
- 「入力欄に入れる」は、答えを herdr-app の `write_to_clipboard` でクリップボードに入れ、ハブの端末にフォーカスを移して 1 回で貼る (`terminal.paste`。
  Enter は押さない)。貼る前に `hc get --json` で端末を見て、`blocked` ならクリップボードにも入れずに止める。`write_to_clipboard` は入れられなくても
  知らせないので、入れた字を読み返し、違えば 3 回まで入れ直し、それでも違えば貼らずにわけを出す。写しのペイン (まとめと問いのペイン) が同時に送らないよう、
  送っている間 (送信も入れるのも) は
  herdr-app の shared の `pjp-hub-panel.sendingUntil` に時刻を置き、ほかのペインはその間は送らずにわけを出す (送り終えたら外す。herdr-app が途中で
  落ちても 35 秒で外れる)
- チケットの行 (チケットの一覧の行と、木の `kind` が `ticket` の行) の ID の右に、小さなコピーのボタンを出す (PR・item の行には出さない)。押すと
  ID の字 (前後の空白を除く) だけを、herdr-app の `cx.write_to_clipboard` で押した中ですぐクリップボードに入れ、ボタンを 1.5 秒 ✓ にする (端末には
  貼らず、Enter も押さない。ID を押すと Notion などの URL を開くのは今までどおり)。panel のペインが送っている間
  (`pjp-hub-panel.sendingUntil` の時刻が過ぎていない間) は写さない。送っているペインでは写すボタンを薄く出して押せなくし、ほかのペインで押すと ✗ にして
  わけの行にわけを出す (「入力欄に入れる」の途中でクリップボードを ID に替えると、答えの代わりに ID が入力欄に貼られる。送信の `hc send` はクリップボードを
  使わないが、同じ印で止める。写す側は印を置かない)
- 図はペインの幅 (一覧とカードの余白を引いた幅) に合わせて縮め・大きくする (0.1〜2 倍。ペインの境を動かすと追う)。幅はアプリの zoom
  (`settings.json` の `zoom`) で割ってから合わせるので、zoom が 1 でなくてもペインの端で切れない。図は panel の文字の % には従わない
- 図をクリックすると、その図だけを大きく出す小窓 (dialog。窓の幅の 92%・高さの 90%) が開く。図は小窓に縦横とも収め (4 倍まで)、marks の
  動きも重ねる。Esc・「閉じる」・図のクリック・小窓の外のクリックで閉じる。小窓は panel と同じ mod を `props.image` で開き、開く mod の名前は
  `main.js` の `MOD` から取るので、写しを試すときは `MOD` を写しの名前に書き換える (書き換えないと、写しの図から本物の panel の小窓が開く)
- 図は herdr-app の home の `pjp-hub-panel-media\` の下から読み、panel.json にはそこからのパスを書く。`image()` は herdr-app の home の
  下しか読めない (scratchpad の絶対パスを渡すと何も出ない)。ハブは図を正本の隣の `fig\` に置き、写しを書く道具が `pjp-hub-panel-media\push\<正本の鍵>\`
  へ写して写しのパスを書き換える (前の形の会話は `pjp-hub-panel-media\<会話ごとのフォルダ>\` にハブが直に置いた)。mod のフォルダには置かない
  (dotfiles が配る所で、書き換えると mod も読み直す)。`pjp-hub-panel-media` はハブの道具と Claude が書く実行時のデータなので、runner は触らない
- `pjp-hub-panel-media` の図は、同じ名前で書き換えても描き直らない (herdr-app がパスで覚えている。保存で描き直るのは `mods\` の下の画像だけ)。道具は
  中身の指紋から写す名前を作るので、ハブが同じ名前で描き直した図も、写しでは別の名前になって描き直る
- SVG の `font-family` は名前を引用符で囲む (`'Yu Gothic UI', 'Meiryo UI', Meiryo, sans-serif`)。囲まないと日本語を混ぜた行が BIZ UDGothic に落ち、
  `~` が `‾` に、`\` が `¥` に化ける
- markdown の文 (節の `text`・問いの `body`) の `[字](URL)`・`<URL>`・素の URL はリンクになり (色・下線・指の形のポインタは TextView が theme から
  決める)、押すと既定のブラウザで開く。開くのは http と https の URL (host のあるもの) だけで、ほかの scheme (`file:`・`mailto:` など) やパスは開かず、
  panel のわけの行 (問いがあれば上の帯のすぐ下の答えの欄、無ければペインの一番下の行) にわけを出す
- markdown の節の `text` に絵だけの行 `![<説明>](<図のパス>)` を書くと、その行で文を切り、そこに小さな絵 (ミニ絵) を出す。図のパスは image の節と同じく
  `pjp-hub-panel-media\` からのパスで、大きさは 1 つ (幅 200・高さ 80 を panel の文字の % で変える。100% で 240×96。ペインの幅には合わせず、入らない
  ときだけ比を保って縮める)。横の位置はすぐ上の行の字の頭 (箇条書きなら記号の後ろ) にそろえ、押すと図と同じ小窓で大きく見る (説明は小窓とポインタの
  ヒントにだけ出す)。パスが決まりの外 (絶対パス・`..`・URL) や図が無いときは、その場所に薄い字で「ミニ絵を出せない: <わけ>」と出す。問いの `body` と
  図の説明ではミニ絵にしない。書き方・置く場所・位置の決め方の正本は `main.js` の頭のコメントの「ミニ絵」:

```markdown
- **畳み方**
  - Done・Canceled で、動くものが無いチケットは上の段だけに畳む
  ![畳む前と後](TKT-n/mini-fold.svg)
- **データ**
  - 新しい節の type work
```

- チケットの一覧と PR の一覧は、節の型 `tickets`・`prs` で書く。panel はハブが書いた行をそのまま出す (panel から gh や Notion を引かない)。行ごとに ID・
  状態の札・題と、その下に一言 (`note`・空白だけを除く) を出し、ID か題を押すと `url` を開く (リンクと同じく http と https だけ)。`note` を持つ行には開け閉めの
  印 (`▸`・`▾`) が付き、押すと `note` を開け閉めできる (節内に畳める行が 1 つでもあれば、畳めない行も印の欄幅だけ左を空けて頭をそろえる)。済んだ行
  (`tickets` は Done・Canceled、`prs` は merged・closed) は小さく薄く出し、`note` がある行は初めから 1 行に畳む。状態の札の色は、チケットの `status`
  (Todo・In Progress・In Review・Done・Canceled・Blocked)、PR の `state` (open・draft・merged・closed) と `ci` (pass・fail・pending) で決まる。
  進み具合の節 (`flow`) も、`steps` を持つ行に開け閉めの印 (`▸`・`▾`) が付き、全部 `done` の行は小さく薄く出して初めから 1 行に畳む。
  色と、知らない値の出し方・開け閉めの正本は `main.js` の頭のコメント:

```json
{ "type": "tickets", "id": "tickets", "title": "チケット", "rows": [
  { "id": "TKT-n", "title": "panel の図を大きく見る", "url": "https://app.notion.com/p/<…>", "status": "In Progress", "note": "PR はまだ" } ] }
{ "type": "prs", "id": "prs", "title": "PR", "rows": [
  { "id": "dotfiles#251", "title": "panel の文字を 1.2 倍に", "url": "https://github.com/pollenjp/dotfiles/pull/251", "state": "merged", "ci": "pass", "note": "当てた" } ] }
```

- チケット・進み具合・PR の木は、節の型 `work` で書く (ハブはまとめのペインの一番上に置く。panel は節を並べ替えない)。行は
  `{ kind, id, title, url, status, state, ci, who, note, steps, children, related }` で、`kind` は `ticket` (省いてよい)・`pr`・`item`。チケットの行の
  `children` に子のチケット・PR・item を入れると 1 段下げて出し、字下げに縦と横の線を引く (3 段まで)。段・子・一言を持つ行 (畳める行。閉じていても) は、
  その行と下の段・一言・子を角の丸い箱で包み、地に前景の色を薄く重ねる。子の箱は親の箱に重なるので、深いほど地が前景の色に寄り (暗い theme では
  明るく、明るい theme では濃く)、同じ深さの箱は同じ色になって組の切れ目が見える。行ごとに ID・状態の札・題・誰が (`who`。枠だけの札)
  を並べ、その下に段 (`steps` の `{ label, state, answer }`。flow の段と同じ札で、`answer` のある段は押せる。下の「段の answer」)・一言 (`note`)・子を出す。
  ID か題を押すと `url` を開く (一覧と同じく http と https だけ)。
  `steps`・`children`・`note` (空白だけを除く) のどれかを持つ行 (`ticket`・`pr`・`item` すべて) に開け閉めの印 (`▸`・`▾`) が出て、下に中身が無い 1 行だけの
  行には出さない。済んだ行 (下に動いているもの (active か blocked の段・open か draft の PR) が無く、チケットは Done・Canceled、PR は merged・closed、item は段が
  全部 done) で畳めるものは初め上の段だけに畳み、下に PR があれば数を足す (「PR 3 本 merged」。`▸` で開き、`▾` で畳む。畳んだ行は小さな字の 1 行で出す。
  下の「済んだもの」)。`related` が true の根の行は、点線の下に「関連」として出す。欄の意味・札の色・畳み方の正本は `main.js` の頭のコメント:

```json
{ "type": "work", "id": "work", "title": "チケット・進み具合・PR", "rows": [
  { "id": "TKT-n", "title": "ハブのチケット", "url": "https://app.notion.com/p/<…>", "status": "In Progress", "who": "ハブ", "children": [
    { "id": "TKT-m", "title": "子のチケット", "url": "https://app.notion.com/p/<…>", "status": "In Progress", "who": "子 C · example-wsl/t6v",
      "steps": [ { "label": "spec", "state": "done" }, { "label": "実装", "state": "active" }, { "label": "PR", "state": "todo" } ], "children": [
      { "kind": "item", "title": "解説動画 (短尺)", "who": "子 D",
        "steps": [ { "label": "作る", "state": "done" }, { "label": "見る", "state": "active", "answer": "TKT-m 解説動画 (短尺 2:41) -> 見た" } ] } ] },
    { "id": "TKT-k", "title": "済んだ子のチケット", "url": "https://app.notion.com/p/<…>", "status": "Done", "who": "子 A", "children": [
      { "kind": "pr", "id": "dotfiles#251", "title": "panel の文字を 1.2 倍に", "url": "https://github.com/pollenjp/dotfiles/pull/251", "state": "merged", "ci": "pass" } ] } ] },
  { "id": "TKT-j", "title": "前の会話のチケット", "url": "https://app.notion.com/p/<…>", "status": "Done", "note": "前の会話", "related": true } ] }
```

- 済んだもの: 済んだ行 (`work` は下に動いているもの (active か blocked の段・open か draft の PR) が無く、チケットは Done・Canceled、PR は
  merged・closed、item は段が全部 done の行。`flow` は段が全部 done の行。`tickets` は Done・Canceled、`prs` は merged・closed の行) と done の段、`done: true` を書いた節 (どの type も) は、消さずに小さな字 (13 と 12 は 10、11 と 10 は 9。
  panel の文字の % に従う) で出す。済んだ行は ID・題・label を薄い色にし、済んだ行どうしの間を詰める。`work` の済んだ行の下 (開いたときの段・一言・子) も小さく、
  下の行も薄い。畳める済んだ行は初めから畳み、畳んだ間は 1 行に収める (題 (flow は label) は入るだけ出して後ろを `…` で省き、work の PR の数は省かずに右に寄せ、
  `who`・flow の `sub` を出さない。`▸` で開くと全部出す)。
  done の段は札の字と余白を小さくする (label は残す)。`done: true` の節は見出しを小さく薄く出して初めから畳み、開いた中身の字も小さい (図とミニ絵の
  大きさはそのまま)。初めて出る節は `done` か `collapsed` なら畳み、`version` を替えずに後から `done` か `collapsed` を書いた節も、手で開けて
  いなければ畳む (外しても、閉じた節は閉じたまま。下の「開け閉めの覚え」)。ハブは済んだものを外さずに残し、済んだ話の節に `done: true` を
  書く (`collapsed: true` も一緒に書くと、`done` を知らない古い mod でも `version` が替わったときに畳む)。正本は `main.js` の頭のコメントの「済んだもの」
- ユーザーの問いへの答えは、節の型 `qa` (Q&A) で書く。答えがほかの子の返答に紛れて、どこで答えたか分からなくならないように、ハブはユーザーに問われたら
  答えをこの節の項目に書く。項目は `{ id, q, at, a, open }` で、1 つの項目がユーザーの問い 1 つとハブの答え 1 つ。panel は項目を枠のついた小さなカードで
  panel.json の順に縦に並べ、節の題の後ろに項目の数を `(N)` で足す。項目の頭の行に `▸`・`▾`・`Q. <q>` (太字)・時刻 (`at`。小さく薄く)・項目の `×` を
  並べ、頭の行を押すと開け閉めする。開いた項目は答え (`a`。markdown の節の `text` と同じく、リンク・ミニ絵・入れ子の箇条書き) を 1 段下げて出す (無い・空
  なら「(まだ答えていない)」)。初めて出る項目は `open` (boolean) のとおりで、無ければ 1 つ目の項目だけを開く (ハブは新しい問いを `items` の頭に足す)。
  開け閉めは下の「開け閉めの覚え」で覚える (閉じた項目は、後から `open` を true にしても閉じたまま)。`id` は節の id ともほかの項目の id とも重ならない
  値にする (開け閉めと消す印の鍵)。
  欄の意味と出し方の正本は `main.js` の頭のコメントの「Q&A」:

```json
{ "type": "qa", "id": "qa", "title": "Q&A", "items": [
  { "id": "qa-1123-1412", "q": "panel の Q&A はどこに出る?", "at": "11/23 14:12", "a": "- まとめのペインの節に出す\n  - 新しい問いは頭に足す" },
  { "id": "qa-1123-1350", "q": "前の問い", "at": "11/23 13:50", "a": "前の答え" } ] }
```

- 開け閉めの覚え: まとめのペイン (`role` が `summary` か無い) は、節・畳める行 (`work` の段・子・一言を持つ行、`flow` の段を持つ行、`tickets`・`prs` の一言を持つ行)・Q&A の項目の開け閉めをトグルごとに覚え、
  panel.json の隣の `panel.view.json` (panel.json の名前の `.json` を `.view.json` に替えた名前) に控える。消す印・押した印のファイルと同じく mod だけが
  書き、ハブは読みも書きもしない。閉じて見えているトグルは、panel.json がどう書き換わっても (`version` を替えても・`collapsed` や `done` を外しても・
  行が動き出しても・`open` を true にしても) 閉じたままで、開くのはユーザーの手 (`▸` を押す・開け閉めのボタン) だけ。初めて出るトグルは今までどおりの
  初めの形 (`done`・`collapsed`・済んだ行・`open`) で、手で開けていない開いたトグルは、ハブが閉じる向きに書くと (`collapsed` や `done` を付けた・行が
  済んだ・`open` を false にした) 閉じる (手で開けたトグルは開いたまま)。`version` を替えて捨てるのは選んだ答えとわけの字だけ。ペインを同じ panel.json
  で開き直しても (herdr-app を上げ直しても) 残る。id の無いトグルは題 (と同じ題の何番目か) で覚え、id が付いても・題が変わっても覚えを引き継ぐ (題と
  位置が一度に変わると別のトグルとみる)。控えを書けなければ、わけを出し、押した開け閉めはペインの中に残して次に書く
- 閉じたまま中身が変わったトグルには、頭の行の `▸` のすぐ後ろ (行は ID や label の前) に 🔔 を出す (済んだ節・行でも字を小さくしない)。比べるのは
  ユーザーが最後に見た中身 (開いて見えていた間と閉じたときの中身) で、開くと消える。`collapsed`・`done`・`open` だけの変化は数えない。閉じた節の中の閉じた
  行が変わると、節にも行にも出る。Windows の herdr-app は絵文字を OS の絵文字の字体で出す (pjp-spaces の 🌱・🗑️ と同じ)。豆腐になったら `main.js` の
  `NEW_MARK` を `●` などに替える
- 子のトグルを持つトグル (畳める行を下に持つ `work`・`flow`・`tickets`・`prs` の節か Q&A の項目を下に持つ節と、畳める行を下に持つ木の行) の頭の行と、上の帯
  (題・更新の時刻の行の下の 1 行に右寄せ) に、開け閉めのボタンをいつも出す (押す 1 手で効く)。字は英語で、トグルと上の帯で同じく、ペインの幅に
  よらず動詞ごとに束ねた `Expand [all] [1 level]`・`Collapse [all] [1 level]` (押せるのは all・1 level の 4 つ。ヒントは `Expand all` などの全部の字)。all はそのトグルと下の全部 (上の帯は全部の節と中の行・項目)、1 level は直下の層だけ
  (Expand がそのトグルと直下の子のトグル、Collapse が直下の子のトグル。孫より下は今のまま。上の帯は節だけ)。ボタンは題の後ろ (節は `×` の左) に
  右寄せで並び、入らなければ動詞の組ごとに次の行へ回る。済んだ節・行でも小さくしない。ボタンを押してもトグルそのものは開け閉めせず、ボタンでの開け閉めはユーザーの手として覚える。
  貼り付いた題の写しのボタンも効く。正本は `main.js` の頭のコメントの「開け閉めの覚え」

- 節を消す印: まとめのペイン (role が `summary` か無い) の、`id` (空でない文字列) のある節の右上に `×` が出る。ユーザーが押すと印が付き (warn の
  点線の枠・題の取り消し線・薄い中身と「次の更新で消える」)、`戻す` で外れる。問いのペインには出ない。Q&A とメモの節の項目 (`id` のあるもの) にも、
  項目の頭の行の右に同じ `×` が 1 つずつ出る (印が付くと、項目の枠が warn の点線になり、問い (メモは label) に取り消し線が引かれ、中身が薄くなる)。印は panel が props の file (写し) の隣の
  `<名前>.dismiss.json` (名前の `.json` を `.dismiss.json` に替えたもの。`panel.json` なら `panel.dismiss.json`) に書く:
  `{ "file": "panel.json", "dismissed": [{ "id": "<節の id>", "title": "<印を付けたときの題>", "at": "<時刻 (UTC)>", "base": "<panel が使う指紋>" }] }`。
  項目の印も同じ `dismissed` に項目の `id` で書き、`title` は印を付けたときの `q` (メモは `label`)、どの節の項目かを `section` (節の id) で足す。
  panel.json はハブだけが書き、印のファイルは panel だけが書く (写しのペインどうしは `writeTextFile` の expected で書き違いを防ぐ)
- 印を付けた後に panel.json の中身が変わると、panel はその節 (項目の印なら、その項目) を出さない (キーの順と空白は比べないので、同じ中身の書き直しは
  変わったと数えない)。ハブが同じ id で書き続けても、印がある間は出さない。panel.json の節にも Q&A・メモの節の項目にも無くなった id の印は、panel が印のファイルから消す。印はファイルに残るので、まとめのペインを
  開き直しても (herdr-app を上げ直しても) 同じに出る (印の後に panel.json が変わっていれば出さず、変わっていなければ印つきで出す)
- 正本から外すのは道具で、`pjp hub panel push`・`qa`・`memo` が、印の付いた id を節の id と Q&A・メモの節の項目の id の両方に当てて外す
  (大文字小文字を区別し、id の無い節と項目は残す。計算は `nix/pkgs/pjp-tools/crates/pjp-panel-schema/src/marks.rs`)。同じ話を続けて出すなら別の
  id (`next-2` など) にする。印のファイルは書き換えない (要らなくなった印は、節や項目を外せば panel が消す)。印は
  `pjp hub panel marks --scratchpad '<…>'` が 1 行の JSON で出す

- 段の answer: チケットの木 (`work`) の行の段に `answer` (1 行の字。問いの `answer` と同じく、それだけで読める「何を -> どうした」) を書くと、panel はその段を
  押せる札にする (ポインタの形・hover・ヒント。色と点滅は今の札のまま)。ハブはユーザーの番の段 (解説動画の「見る」・手で確かめる段) に書き、ユーザーは
  panel を押して「見た」「済んだ」をハブに伝える。押すと (①) 段の並びのすぐ下に「「<answer>」を送る?」と `送る`・`やめる` の小さな確かめが出る (②。もう
  一度段を押すと `やめる` と同じ)。`送る` は問いの「送信」と同じ手 (`hc send`) で `answer` をハブの端末へ送り、
  送れたら確かめの代わりに「「<answer>」を送った」と出す (ハブの端末が確かめの画面で止まっているときは送らず、わけを出す)。`やめる` は何も送らない。
  空・改行を含む `answer` の段は押せないまま。flow の節の段の `answer` は見ない
- merge の段: label が `merge` (前後の空白を除き、大文字小文字を問わない) で `state` が `active` の段に `answer` が無ければ、panel がその行と下
  (深さを問わない `children`) の `kind` が `pr` で `state` が `open` (draft は数えない) の行の `id` から `answer` を作り (`dotfiles#12 -> merge して`。
  2 本以上なら `・` で並べる)、押せる札にする。ハブは merge の段に `answer` を書かなくても、ユーザーが panel から merge を頼める。open の PR の
  行が無ければ押せないまま。欄の意味の正本は `main.js` の頭のコメントの「merge の段」
- 段の選択肢: 段に `choices` (`[{ "label": "<ボタンの字>", "answer": "<送る文>" }]`) を書くと、panel はその段を押せる札にし、押すと (①) 段の並びの
  すぐ下に選択肢のボタンと `やめる` の箱を出す。ボタンを押す (②) と、確かめを挟まずにその `answer` を `hc send` でハブの端末へ送り、「「<label>」を
  送った (<answer>)」と出す。`choices` のある段は `answer` を見ない (merge の段の `answer` も作らない)。押した印には `choices` (選択肢の `answer` の
  並び) を足し、`answer` は送れたときだけ選んだもの (ほかは空の字。ハブは選ばずに離れた印を拾わない)。ハブは dotfiles を当てる段に
  `apply-all`・`apply-single`・`apply済み` を、release の要る repo の PR の merge の段に、merge と release の可否を組にした選択肢を書く。
  `/` で始まる `answer` (`/pjp-dotfiles-apply-all`) は札の無い発言として届き、slash command として流れる。
  欄の意味の正本は `main.js` の頭のコメントの「段の選択肢」、ハブの決まりは pjp-hc-hub の `references/panel-steps.md` の「段の選択肢 (選んで送る)」
- 段を押すと、panel は props の file (写し) の隣の `<名前>.steps.json` (名前の `.json` を `.steps.json` に替えたもの。`panel.json` なら
  `panel.steps.json`) に押した印を書く (ハブは `pjp hub panel marks` で読む)。`送る` を押さずに置いた印もハブが拾えるように、押した時に書く:
  `{ "file": "panel.json", "pressed": [{ "section": "<work の節の id>", "row": "<行の id。id の無い行は @ と木の中の位置 (例 @0.2)>", "label": "<段の label>", "answer": "<押したときの answer>", "at": "<時刻 (UTC)>", "sent": false }] }`。
  `送る` で送れたら `sent` が true になり、`やめる` で印が外れる。同じ section・row・label で `answer` の同じ段が panel.json から無くなると、panel が
  印を外す。消す印と同じく、印のファイルは panel だけが書く。欄の意味の正本は `main.js` の頭のコメントの「段の answer」
- ハブは panel.json を書く前に、`sent` が false の印を「ユーザーがその `answer` を送った」とみなして、端末で `answer` が届いたときと同じに扱う
  (`sent` が true の印は端末に届いているので数えない)。拾うのは `pjp hub panel marks` の `pending` で、今の panel.json の、印の `section` と同じ id の
  work の節の木 (深さを問わず) に、`label` と `answer` の同じ段がある印の `answer` だけを出す (無い印は、もう扱って `answer` を外した段のもの。
  まとめのペインが閉じている間は、panel が印を外せずに残る)。`answer` の無い merge の段は、panel と同じ決まりで作って比べる (mod の `merge-step.js` と
  crate `pjp-panel-schema` の `marks.rs` の試験が、同じ見本 `tests/merge-answer.json` を読む)。扱ったら、その段の `answer` を外し、`state` を `done` に
  して書く (panel が印を外す)。手順の正本は skill pjp-hc-hub の `references/panel-steps.md`

### herdr-app のキー

旧 herdr (外した `herdr/config.toml` の `[keys]`。[herdr の TUI をやめた](#herdr-の-tui-をやめた)) と同じ手で herdr-app を操るキー。herdr-app の `keys.json` には 2 回に分けて打つキー (prefix) の
仕組みが無いので、prefix は自作の mod `pjp-prefix` (小窓) で作る。keys.json に dotfiles のキーを書き足すのは runner の手順 `herdr-app-keys` (order 99)、
mod を置くのは `herdr-app-mods` ([前節](#herdr-app-の-mod))。どちらも `dotfiles apply` が流す (on/off は `windowsHerdr`。Linux の herdr-app には、
同じキーを setup の手順 `bootstrap-herdr-app` が同じ決まりで書き足す。[`nix/README.md`](../nix/README.md#herdr-app-linux-のキーと-mod))。経緯は dotfiles-private の ADR 070 (`docs/adr/070_win_herdr_app_keys_*`) と、space の移動を `Ctrl+PageUp/Down` と
`Ctrl+Alt+↑↓` にした ADR 085 (`docs/adr/085_win_herdr_app_space_ctrl_alt_*`)、prefix の後の `c` (新しいタブ) を足した ADR 086
(`docs/adr/086_win_herdr_app_prefix_c_new_tab_*`)、`Shift+C`・`Shift+G` の worktree の名前の頭を `hc/` にした ADR 088
(`docs/adr/088_win_herdr_app_worktree_hc_prefix_*`)、prefix の後の端末を止めてから space を閉じて worktree を消すキーを足した ADR 100
(`docs/adr/100_win_herdr_app_prefix_worktree_remove_*`)、そのキーを `Shift+Q` から `Shift+D` に替えた ADR 102
(`docs/adr/102_win_herdr_app_prefix_worktree_remove_shift_d_*`)、さらに Shift なしの `d` に替え、prefix なしの `Ctrl+Q` でも開けるようにした
ADR 103 (`docs/adr/103_win_herdr_app_prefix_worktree_remove_d_*`)、サイドパネルのタブを `Ctrl+Shift+←→` で切り替えるキーを足した ADR 108
(`docs/adr/108_win_herdr_app_sidebar_tab_keys_*`)、そのキーを `Ctrl+Alt+←→` に替えた ADR 110 (`docs/adr/110_win_herdr_app_sidebar_tab_keys_ctrl_alt_*`)。

```powershell
dotfiles check --steps herdr-app-mods,herdr-app-keys             # 差を見る (何も書かない)
dotfiles apply --dry-run --steps herdr-app-mods,herdr-app-keys   # することを出す
dotfiles apply --steps herdr-app-mods,herdr-app-keys             # 置く・書き足す (herdr-app は保存するとすぐ読み直す)
```

| キー | herdr-app ですること | 旧 herdr |
| --- | --- | --- |
| `Ctrl+PageUp`・`Ctrl+PageDown` | 前・次の space (`space.prev`・`space.next`。herdr-app の既定ではタブの移動) | `previous_workspace`・`next_workspace` (旧 herdr は `Ctrl+Alt+↑↓`。旧 herdr は PageUp・PageDown をキーに使えない) |
| `Ctrl+Alt+↑`・`Ctrl+Alt+↓` | `global` では前・次の space (`space.prev`・`space.next`)。`layout:pjp-main` では `pjp-sidebar-tabs.root-prev`・`.root-next` になり、ConvTree タブ表示中のみ ConvTree の root (開いている群の最上位 space) を上下端ループで移動し、他タブ表示中は既存の `space.prev`・`space.next` へフォールバックする ([ConvTree](#convtree-pjp-convo-tree)) | 同じキー (`previous_workspace`・`next_workspace`) |
| `Alt+↑`・`Alt+↓` | `layout:pjp-main` を出している間だけ `pjp-sidebar-tabs.item-prev`・`.item-next` になり、ConvTree タブ表示中のみ ConvTree の表示中 item (ペインと畳み/空 space、子孫含む) を上下端ループで移動し、他タブ表示中は既存の `agent.prev`・`agent.next` へフォールバックする ([ConvTree](#convtree-pjp-convo-tree)) | (無い) |
| `Ctrl+↑`・`Ctrl+↓` | 前・次のタブ (`tab.prev`・`tab.next`) | `previous_tab`・`next_tab` |
| `Ctrl+K` | prefix の小窓を開く (`mod.open:pjp-prefix`) | `prefix` |
| `Ctrl+Alt+←`・`Ctrl+Alt+→` | layout pjp-main を出している間だけ、左のサイドパネルのタブを 1 つ左・右へ送る (ConvTree ⇄ MQ ⇄ Spaces ⇄ Agents。タブの mod に `pjp-sidebar-tabs.prev`・`.next` を渡し、mod が `layout.select` で stack `sidebar-lists` の子を選ぶ。端で回らない。[サイドパネルのタブ](#サイドパネルのタブ-pjp-sidebar-tabs)) | (無い) |
| `Ctrl+Q` | prefix の後の `d` と同じ確かめの小窓を開く (`mod.open:pjp-worktree-remove`。今の space の端末を全部止めて worktree を消す。下の `d` の説明) | (無い) |
| prefix → `Shift+C` | 名前を自動で付けた worktree を作り、新しい space で開く | `new_worktree` |
| prefix → `Shift+G` | 同じく worktree を作り、新しい space の最初のタブで Claude Code を起動する | `new_worktree` (旧 herdr は `Shift+C` と同じ) |
| prefix → `v`・`\|` | 右に分割 (`pane.split` の right) | `split_vertical` |
| prefix → `-`・`Shift+S` | 下に分割 (`pane.split` の down) | `split_horizontal` |
| prefix → `n`・`p` | 次・前のタブ | `next_tab`・`previous_tab` |
| prefix → `c` | 新しいタブ (`tab.new`。`Ctrl+Shift+T` (herdr-app の既定) と同じく、今の space の focus のペインのフォルダで開く) | (無い) |
| prefix → `Shift+T`・`,` | タブの名前を変える (名前を訊く) | `rename_tab` |
| prefix → `Tab`・`o` | 今のタブの次のペイン (端末のペインを順に回る) | `cycle_pane_next` |
| prefix → `g`・`"` | 端末の picker (`mod.open:picker`) | `goto` |
| prefix → `Shift+O` | 次のエージェント (`agent.next`) | `open_notification_target` の代わり |
| prefix → `d` | 今の space の端末を全部止め、終わるのを待ってから space を閉じて worktree を消す (確かめの小窓 `pjp-worktree-remove` で Enter を待つ。branch は残す) | (無い。旧 herdr の `d` は `detach`) |
| prefix → `Ctrl+K` | prefix を開く前の端末へ `Ctrl+K` を送る (shell の行末まで消すなど、端末のプログラムの `Ctrl+K` を使うとき) | (無い) |

- 割り当てないもの: detach (`q`) と設定の読み直し (`Shift+R`)。herdr-app は窓を閉じても端末が止まらず、設定は保存するとすぐ読み直す。
  旧 herdr で detach のもう 1 つのキーだった `d` は、herdr-app では worktree を消すキー (上の表) にした。旧 herdr の detach のつもりで押しても、
  確かめの小窓が開くだけで、Enter を押すまで端末も space も worktree も触らない (Esc で何もせずに閉じる)。`Ctrl+K` の後に `d` で始まる語を
  打ち続けて Enter まで押しても、小窓はキーが届いた後の Enter と開いてすぐの Enter で進まない (下の `d` の説明)
- prefix の小窓は窓の上の方に出て、押せるキーの一覧を出す (行を押しても同じ命令)。`Esc` で取り消し、割り当てに無いキーは何もせずに閉じる。キーは打った
  文字で見るので、日本語の配列でも `"` (Shift+2)・`|` (Shift+¥) で届く
- `Ctrl+K` は shell などのプログラムが使うキー (bash・fish の行末まで消すなど) で、herdr-app に取られる (herdr-app の案内も、prefix に使うと何を
  取るかを伝えるよう書いている)。端末のプログラムに送るときは、prefix の後にもう一度 `Ctrl+K`。小窓に focus がある間の `Ctrl+K` を mod に
  渡すのは keys.json の section `mod:pjp-prefix` (細かい section が `global` より勝つ。無いと `global` の `Ctrl+K` が小窓を閉じるだけになる)
- `Ctrl+Q` も herdr-app に取られ、端末のプログラムには届かない (端末の XON・Emacs の quoted-insert など)。確かめの小窓に focus がある間の `Ctrl+Q` は、
  keys.json の section `mod:pjp-worktree-remove` が mod の命令 (`pjp-worktree-remove.again`) にし、`Esc` と同じに扱う (小窓を閉じる。止めている間は
  閉じない)。無いと `global` の `Ctrl+Q` (mod.open の 2 回目) が小窓を閉じ、止めている途中の仕事を打ち切る。focus が小窓の外 (端末を押した後など) に
  あるときの `Ctrl+Q` は `global` のまま小窓を閉じるので、止めている間は押さない (途中で止まったら通知が出て、もう一度開いて続きを流せる)
- `Ctrl+Alt+←→` (サイドパネルのタブ) は keys.json の section `layout:pjp-main` に書く (その layout を出している間だけ効き、`global` より勝つ)。
  action は mod への命令 (`"pjp-sidebar-tabs.prev"`・`"pjp-sidebar-tabs.next"`。herdr-app が、出ているタブの mod の `nextCommand()` に渡す)。タブは
  左から ConvTree・MQ・Spaces・Agents で、`←` で 1 つ左、`→` で 1 つ右 (端のタブで押しても何も替わらない)。前はキーごとに決まった子を選ぶ
  `layout.select` (`←` で Spaces、`→` で Agents) を書いていたが、タブが 3 つ以上になって左右に送れなくなったので命令にした (記録どおりの前の値は、次の
  apply で書き換わる)。**pjp-main を出している間は、このキーは端末のプログラムに届かない**。表示を main に戻せば、section が効かず端末に届く。section `terminal` に同じキーを書くと (herdr-app の既定には無い)、そちらが勝って
  タブは替わらない。`Ctrl+Alt+↑↓` (space の移動) と同じく、Ctrl+Alt は Windows で AltGr として読まれるが、矢印は字を打たないので打てなくなる字は無い。
  グラフィックのドライバーなどが `Ctrl+Alt+矢印` を global hotkey に取っている PC では、herdr-app に届かずタブが替わらない。前に当てた
  `Ctrl+Shift+←→` は割り当てない (記録どおりの値なら、次の apply で keys.json から外れ、端末のプログラムに届く)
- `Ctrl+Alt+↑↓` (root 移動) と `Alt+↑↓` (item 移動) も keys.json の section `layout:pjp-main` に置き (`pjp-sidebar-tabs.root-prev` / `.root-next`・`.item-prev` / `.item-next`)、サイドパネル上端に常駐する `pjp-sidebar-tabs` が表示中のタブを見て振り分ける。ConvTree (`convo`) を開いているときだけ `pjp-convo-tree.<命令>` へ委譲し、MQ・Spaces・Agents 等の別タブ表示中は既存の `space.prev` / `space.next`・`agent.prev` / `agent.next` を実行する (`global` の `ctrl-alt-up/down` は残すため `main` レイアウトには影響しない)。**制約**: `Ctrl+Shift+B` でサイドバー自体を完全に非表示にしている間は `pjp-sidebar-tabs` も非表示になるため、これら 4 キーは発火しない (rail 最小化時は動作する)
- space の移動は `Ctrl+PageUp`・`Ctrl+PageDown` と `Ctrl+Alt+↑↓` の両方。`Ctrl+PageUp`・`Ctrl+PageDown` は herdr-app の既定ではタブの移動
  (`tab.prev`・`tab.next`) に使うキーなので、repo の `herdr-app/keys.defaults.json` にその既定の値を書いて上書きする (下の「書き足し方」)。タブの移動は
  `Ctrl+↑↓` と、herdr-app の既定の `Ctrl+Tab`・`Ctrl+Shift+Tab`・`Alt+]`・`Alt+[` が残る。`Ctrl+PageUp`・`Ctrl+PageDown` は herdr-app の既定でも取って
  いるキーで、端末のプログラムに届かないのは前と同じ。`Ctrl+Alt+↑↓` も herdr-app が取るので、端末のプログラムには届かない
- `Ctrl+Alt+↑↓` は旧 herdr の workspace の移動と同じキー。Windows では Ctrl+Alt が AltGr として読まれるので、herdr-app の案内 (home の `AGENTS.md` の
  Keys の節) は、Ctrl+Alt のキーを自分からは選ばず、頼まれて割り当てるときは打てなくなる字を伝えるよう書いている。矢印は AltGr を足しても字を打たない
  ので、打てなくなる字は無い。グラフィックのドライバーなどが `Ctrl+Alt+矢印` を global hotkey に取っている PC (画面を回すキーなど) では、herdr-app に
  届かず space が移らない。前に space の移動に使った `Ctrl+Shift+↑↓` は割り当てない (当てると、記録どおりの値なら keys.json から外れ、端末のプログラムに
  届く)
- 旧 herdr は PageUp・PageDown をキーの名前に持たない (0.9.5 でも、どう綴っても `herdr config check` が invalid keybinding にする。
  前の WSL の herdr の設定のコメントに書いていた) ので、旧 herdr の workspace の移動は `Ctrl+Alt+↑↓` のまま。herdr-app の中で
  旧 herdr を動かすと、`Ctrl+Alt+↑↓` も `Ctrl+PageUp`・`Ctrl+PageDown` も herdr-app が先に取り (herdr-app の space が移る)、旧 herdr には届かない。
  旧 herdr の workspace を `Ctrl+Alt+↑↓` で移るなら、herdr-app の外 (Windows Terminal など) で旧 herdr を開く
- worktree の名前は `hc/<形容詞>-<名詞>-<16 進 4 桁>` (例 `hc/calm-river-8281`。フォルダは `~/.herdr/worktrees/<repo>/hc-calm-river-8281`)。
  頭の `hc/` (herdr-app と hc の世代の印) は、旧 herdr が付ける `worktree/<形容詞>-<名詞>-<16 進 4 桁>` とずらすために付けた。前は同じ形だと、Windows のハブ
  (`%USERPROFILE%\h`) の worktree の branch が WSL の旧 herdr のハブ (`~/h`) のものと丸ごと重なり、両方のマシンの見回り役が同じハブの
  チケットを読みえた (claude-skills の spec `docs/superpowers/specs/2026-11-15-windows-herdr-app-hc-design.md` の §7.10。旧 herdr と WSL の見回り役はやめたが、
  名前の形はそのまま)。prefix を開く前に focus があった
  ペインのフォルダの repo に、同じ名前の branch があれば名前を作り直してから、herdr-app の worktree の小窓に渡す。小窓は Enter を待たずに、その
  checkout の HEAD から branch を切って worktree を作り、新しい space を開く (sidebar では repo の space の下に並ぶ)。machine (WSL・SSH の先) の space
  なら、その machine で作る。git の repo でないフォルダでは、小窓がわけを出す
- prefix の後の `d` (と prefix なしの `Ctrl+Q`) は、ゴミ箱の印 (🗑️) の付いた space などを片付けるキー。herdr-app の同梱の Remove worktree (space の
  menu) は `space.close` を打ってすぐ `git worktree remove` を打つので、Windows では space の shell や Claude Code がまだ worktree のフォルダを今の
  フォルダにしている間に git が消しに行き、`failed to delete '…': Permission denied` で落ちる (git は登録を消してから落ちるので、空のフォルダだけが
  残る)。`d` と `Ctrl+Q` は確かめの小窓 (`pjp-worktree-remove`。外を押しても閉じない window) を開き、Enter (か「止めて消す」) で次の順に進める。
  `d` は prefix を開く前の space、`Ctrl+Q` は focus のある space を消す。Enter には守りが 2 つある (どちらもボタンには効かない):
  - 小窓が開いてからキー (字と空白、`Ctrl+C`・`Ctrl+R` など Ctrl・Alt・Win を足したキー。修飾キーだけ・押しっぱなしの繰り返し・Tab・矢印は数えない)
    が 1 つでも届いたら、その小窓では Enter で進めない (止めたときのやり直しも)。`d` や `Ctrl+Q` の後に、端末へ打つつもりのキーを打ち続けて Enter まで
    押しても消さないため。進めるならボタン (「止めて消す」・「やり直す」) を押すか、Esc で閉じて開き直す
  - 開いてから 1 秒の間の Enter は受けず、受けなかった Enter からも 1 秒を数え直す。`Ctrl+Q` を押し違えた直後の Enter と、続けて押す Enter で消さない
    ため。小窓を見てから、1 秒あけて Enter を押せば進む

  Enter を受けなかったときは小窓にわけが出る。わざと消すときは、`Ctrl+K` → `d` か `Ctrl+Q` で開き、小窓を見てから Enter を押す。進めた後は、済むまで
  Esc で閉じない (小窓を閉じると、小窓の仕事は herdr-app に打ち切られる)。済めば小窓は自分で閉じ、済んだ・止まったは通知で出る。layout の切り替え
  などで閉じられたら、どこで止まったかを通知で出す (残っていれば、もう一度 prefix の後の `d` か `Ctrl+Q` で続きを流す)
  1. 止める端末と裏セッション: space の全タブの端末 (ペインの無い space の端末も) と、同じ machine の生きた端末のうちフォルダが worktree の中のもの (ほかの space の
     端末・`hc run` の手伝いの端末。小窓では分けて出し、ほかの space の端末は赤い警告にも出す) に加え、同じ machine の `$HOME/.claude*` のうち `daemon/roster.json` に
     worktree 配下の `cwd` と生きたプロセスがあるアカウントの Claude Code 裏セッション (`background`) も確認一覧に出す (休止中の daemon は起こさず、該当が無ければ
     `claude` コマンドを呼ばない)。端末には `hc kill`、裏セッションには該当アカウントの `CLAUDE_CONFIG_DIR` で `claude stop <id>` を並べて打ち (会話履歴は残り後で
     再開できる。他 worktree や daemon 本体は止めない)、全部が終わる (`hc` が finished、裏セッションは PID 終了かつ `roster.json` / `claude agents` から消える) まで待つ。
     60 秒で止まらなければ、space と worktree に触らずに止まり、残った端末・裏セッションを出す (小窓で Enter を押すとやり直す)
  2. space を閉じる (`space.close`)。`git worktree remove` は、同梱の Remove と同じく未 commit の変更か submodule があるときだけ `--force`
     (小窓が警告を出す)。git の登録が残ったまま落ちる間は、間を置いてやり直す。git が登録を消してフォルダだけが残ったら、中身が空のフォルダだけを
     消す (ファイル・symlink・junction が残っている・フォルダそのものがリンクなら、消さずに知らせる)。Windows の `powershell.exe` は先頭で BOM 無し UTF-8
     (`[Console]::OutputEncoding` と `$OutputEncoding`) に揃えて文字化けを防ぐ。Windows で消せなければ、初めの失敗と最後の試行の後に自ユーザーのプロセスの
     CWD (と親の PID、herdr-core・hc のコマンドライン) を調べ、worktree 配下を握るプロセスを見る。hc の core の一族 (herdr-core の serve・hold・connect と、
     core が起こした machine のつなぎ `wsl`・`wslhost`・`ssh`) が握っていれば、待っても止まらないので、やり直さずに打ち切る ([hc の core の今のフォルダ](#hc-の-core-の今のフォルダ))。
     このときは ✗ でなく「空のフォルダが残った」の警告 (! の行と通知) にし、わけと握っているプロセスを出して、フォルダを herdr-app の home の
     `pjp-worktree-remove.leftovers.json` に控える。控えたフォルダは、次に小窓を開いたときに裏で見て、控えの repo の worktree の登録に無く、リンクでなく、
     中身が空なら消す (消せなければ控えたまま。登録に戻った・中身やリンクができたものは触らずに控えから外す)。一族でないプロセスだけなら最後まで待ち、
     その `プロセス名 (PID)` をエラー文に添える。`git worktree prune` は打たない (repo の全部の worktree に効くため)
  3. branch は消さない。linked worktree でない (repo の main の checkout・git の外)・`git worktree lock` があるときは、わけを出して何もしない。
     WSL・SSH の先の machine の space でも同じに動く (git・`claude`・フォルダ削除はその machine で打つ。経緯は dotfiles-private の ADR 100・102・103・149・156)
- `Shift+G` で起動するのは、`c` (`agent-selector claude`) で打ってすぐ Enter したときと同じ引数の claude
  (`claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions`。effort と model を明示し、Remote Control は付けない)。選ぶ画面は挟まず、直に claude を起こす。
  argv で起こすので、fish の abbr・bash の alias は広がらず、中身を並べている。machine の space でも同じ argv で、claude が PATH に無ければ herdr-app が
  端末のエラーを出し、shell が残る。selector の既定 (`nix/pkgs/agent-selector/src/choice.rs` の `CLAUDE_DEFAULT_ARGS`) を直すときは `pjp-prefix/main.js` の `CLAUDE` もそろえる
  (runner の試験 `claude_argv_matches_selector_default` が突き合わせる)
- 書き足し方: repo の `herdr-app/keys.json` (herdr-app の keys.json と同じ形で、dotfiles が持つキーだけ) を、herdr-app の home の `keys.json` に足す。
  ほかのキー・section と順は残し、キーの順を見ずに同じなら書かない。書いたキーは `%LOCALAPPDATA%\dotfiles\state\herdr-app-keys.applied.json` に記録し、
  repo から消したキーは、今の値が記録どおりなら外す (空になった section も外す)。dotfiles が書いた値でないキー (herdr-app の既定・手で書いた値) と、
  書いた後に herdr-app の側で書き換えたキーは、上書きせずに ⚠ で知らせる (残すなら repo の `herdr-app/keys.json` に取り込み、dotfiles の値にするなら
  `dotfiles apply --steps herdr-app-keys --force`)。書く前の中身を `%LOCALAPPDATA%\dotfiles\state\herdr-app-keys\backup\` に写す (いちばん古いものと、
  新しい方から 10 個)
- herdr-app の既定のキーを替える: repo の `herdr-app/keys.defaults.json` (keys.json と同じ形) に、dotfiles が上書きしてよい herdr-app の既定の値を書く
  (今は `global` の `ctrl-pageup` = `tab.prev`・`ctrl-pagedown` = `tab.next`)。今の値がその値なら、⚠ を出さずに書き換えて記録する (新しい PC でも、
  逃げ道のキーで既定に戻されたときも)。ほかの値 (手で変えた値・herdr-app の別の版の既定) は今までどおり ⚠ で飛ばす。repo の keys.json から消した
  キーは、今の値が記録どおりなら、keys.defaults.json に値があれば外さずにその値へ戻す (外すと herdr-app のそのキーが無くなるので、keys.defaults.json の
  行は残す)。`--force` はほかの衝突も上書きするので、既定のキーを替えるためには使わない
- **keys.json を一度書き換えると、herdr-app を上げても新しい既定のキーは足されない。** herdr-app は手を入れていない keys.json だけを新しい版の既定に替え、
  少しでも書き換えたファイルは丸ごとユーザーのものとして残す (herdr-app の home の `AGENTS.md` の Keys の節)。herdr-app を上げたら、更新ノート
  (Settings → Updates の What's new。命令は `app.whats_new`) を見る。既定のキーが増えた版は「keys.json を書き換えたなら自分で足す」として、足すキーと
  section を書いている (例: section `terminal` に `"ctrl-shift-f": "terminal.search"`)。要るものを手で足す (どの PC でも使うなら repo の
  `herdr-app/keys.json` に足す)。dotfiles が固定した版を上げる PR では、上げる版までの CHANGELOG で見て、その PR で repo に足す
  ([固定した版を上げる](#固定した版を上げる)の 3)。runner の新しい版の知らせ (`pin-updates`) も、herdr-app に知らせる版 (出てから 7 日以上たった版) があればこの注意を添える
  ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))
- keys.json が無ければ書かない (herdr-app をまだ起こしていない新しい PC)。herdr-app は keys.json をキーの全部として読むので、dotfiles のキーだけの
  ファイルを作ると既定のキーが無くなる。herdr-app を一度起こしてから `dotfiles apply --steps herdr-app-keys`。herdr-app の逃げ道のキー
  (`Ctrl+Alt+Shift+Esc`) は keys.json を `keys.json.reset-<時刻>` へ退けて既定に戻すので、その後も `dotfiles apply --steps herdr-app-keys` で足し直す
- herdr-app は keys.json を保存するとすぐ読み直す。読めなければ前に読めたキーのまま動き、隣の `keys.error` にわけを書く。書き足した後は少し置いて
  `dotfiles check --steps herdr-app-keys` を流すと、`keys.error` があれば ※ で知らせる (書いたその apply では、`keys.error` は前の中身のものなので
  知らせない。`herdr-app status | Out-String` でも見られる)。section は細かい方が勝つ (`terminal` > `layout:<名前>` > `global`) ので、`terminal` に同じキーを書くと、端末に
  focus がある間はそちらが効く
- キーを足す・変えるときは repo の `herdr-app/keys.json` を直す (prefix の後のキーは `pjp-prefix/main.js` の `BINDINGS`。herdr-app の既定のキーを替える
  ときは `herdr-app/keys.defaults.json` にその既定の値も書く)。キーの書き方と命令の名前は、herdr-app の home の `AGENTS.md` の Keys の節と
  `herdr-app commands`。既定の値は、herdr-app を一度も書き換えていない keys.json (新しい PC で herdr-app が書いたもの) で見る

### herdr-app の印 (pjp-spaces)

herdr-app の sidebar の space の行の 2 行目に、旧 herdr の sidebar の 2 行目と同じハブと子の印 (`🌱`・`🌳[N]`・`🔄`・`👀`・`🗑️`・`↑ TKT-n`) を出す。
印を出すのは dotfiles のハブの mod `pjp-spaces` (`herdr-app/mods/pjp-spaces/`。herdr-app の同梱の mod `spaces` を写して印を足したもの。claude-skills の
spec `docs/superpowers/specs/2026-11-15-windows-herdr-app-hc-design.md` の §7.5・W2-4)。runner の手順 `herdr-app-pjp-spaces` (order 98) がそれを
herdr-app の home に置き、同梱の layout `main` を写した自分の layout `pjp-main` の sidebar の spaces を pjp-spaces に替える。
`dotfiles apply` が流す (on/off はハブの手順 `hc-hub` と同じ `herdrHub`。`windowsHerdr` だけのホストには置かない。
`herdr-app-mods` はこの mod を配らない)。Linux の herdr-app には、同じ決まりを setup の手順 `bootstrap-herdr-app` が置く (ホストのファイルで
`dotfiles.herdrApp.hub.enable` を明示したホストだけ。[`nix/README.md`](../nix/README.md#herdr-app-linux-のキーと-mod))。経緯は dotfiles-private の ADR 072 (`docs/adr/072_win_herdr_app_pjp_spaces_*`)。claude-skills から dotfiles に
移した経緯は ADR 124 (`docs/adr/124_*`)。herdr-app 0.1.19 からの同梱の main (sidebar を mod `sheet-side` が描く) に合わせた差し替えは ADR 162
(`docs/adr/162_win_herdr_app_sheet_side_spaces_*`)。

```powershell
dotfiles check --steps herdr-app-pjp-spaces             # 差を見る (何も書かない)
dotfiles apply --dry-run --steps herdr-app-pjp-spaces   # することを出す
dotfiles apply --steps herdr-app-pjp-spaces             # 置く。初めて置くときは、表示する layout が pjp-main に替わる (画面が替わる)
```

| 置くもの | 置き先 (herdr-app の home の下) | 置き方 |
| --- | --- | --- |
| dotfiles の `herdr-app/mods/pjp-spaces/` (`main.js`・`marks.js`・`mod.json`) | `mods\pjp-spaces\` | `herdr-app-mods` と同じ記録つきのコピー (記録は `%LOCALAPPDATA%\dotfiles\state\herdr-app-pjp-spaces.deployed.json`。前の runner が claude-skills の clone から置いたものも、同じ記録で引き継ぐ) |
| 同梱の `layouts\main.json` の、spaces を指す block (herdr-app 0.1.18 までは `content.mod` が `spaces`、0.1.19 からは `content.mod` が `sheet-side` で `props.part` が `spaces`。後者は `props.part` を外す) を `pjp-spaces` に替え、`pjp-sidebar-tabs` が置けていれば `sidebar-lists` をタブの stack にしたもの (`pjp-convo-tree` も置けていれば一番左に ConvTree のタブを足して既定で開き、`pjp-mq-sidebar` も置けていればその右に MQ のタブ、`pjp-attention-tray` も置けていれば下部に要判断トレイ `sidebar-attention` を足す。[サイドパネルのタブ](#サイドパネルのタブ-pjp-sidebar-tabs)) に、さらに `pjp-nav-history` が置けていれば `work-bottom` (旧版 main は `work` 末尾 0px) へ履歴ナビゲーション `nav-history` を足したもの ([履歴ナビゲーション](#履歴ナビゲーション-pjp-nav-history)) | `layouts\pjp-main.json` | 初めては `herdr-app do layout.clone '{"name":"main","as":"pjp-main"}'` で写してから替える。その後は runner が今の main から作り直す (同じ記録) |

- **初めて置く apply は、表示する layout を main から pjp-main に替える** (`layout.clone` は写した layout へ表示を替える)。sidebar の幅などの clicks
  (`layouts\.state\`) は herdr-app が clone で写すので、main で広げた幅のまま。表示を替えるのはこの 1 回だけ。表示が main でない (ほかの layout を
  選んでいる) ときは作らずに · で知らせる。herdr-app の窓が開いていないと clone が落ちる (⚠。窓を開いて流し直す)
- runner が herdr-app に打つのは `herdr-app do layout.clone` だけ (窓を止めない・立て直さない。出力を受けて終わりまで待つ)。表示している layout は herdr-app の home の `shared.json`
  の `layout` で読む。同梱の `main.json` は直さない (herdr-app は起動のたびに同梱のファイルを書き戻し、直したものは `main-edited` に移す)
- herdr-app を上げて main が変わったら、`dotfiles check` が pjp-main の行に変わった node を出す (⚠。例「同梱の main から作り直す。変わった node:
  sidebar・status」)。`dotfiles apply` が今の main に同じ差し替えをした形へ書き直す (clone し直さない。`cloned_from` と clicks は残る)。main が変えた
  欄は、herdr-app の決まり (ファイルを直した欄はファイルが clicks に勝つ) で新しい値になる
- herdr-app を上げる apply (手順 `herdr-app`) の中では、動いている app は前の版のままで、`layouts\main.json` も前の版の同梱のまま (herdr-app は
  起動のたびに同梱の main を書き戻す)。新しい版は app を開き直したときに main を書くので、pjp-main が新しい main に合うのは、開き直した後の
  `dotfiles apply` (`--steps herdr-app-pjp-spaces` で絞れる) から。それまでは前の形の pjp-main のまま動く (前の形が指す同梱の mod `workspace-chrome`・
  `agents`・`tabs`・`pane`・`workspace-status` は、0.1.19 からも自分の layout から使える mod として同梱に残る。0.1.20 の同梱の `AGENTS.md`)
- runner が替えるのは spaces の block と `sidebar-lists` (タブ) だけで、pjp-main のほかの所は main のまま。0.1.19 からの main では、sidebar の上の行
  (`sidebar-top`。検索と sidebar のボタン)・下の行 (`sidebar-footer`。machine と Settings)・Agents のタブ (`sheet-side` の agents の部分)・タブの帯
  (`sheet-tabs`)・ペインの見出し (`sheet-pane`) が新しい見た目になり、status の行は無くなる。Settings › Look の選択 (Pane gaps・Sidebar button・
  Space marks・Helpers。main の `options`) も pjp-main に写り、選んだ値は `settings.json` の `layouts.pjp-main` に残る。Space marks を読むのは
  `sheet-side` の Spaces だけなので、pjp-spaces の行は前と同じ avatar (色の四角に頭の字か絵文字) のまま
- pjp-main.json を手で直すと、次の apply は書き直さずに ⚠ で知らせる。残すなら別の名前の layout に写して使い
  (`herdr-app do layout.clone --name pjp-main --as <名前> | Out-String`)、main から作り直すなら `dotfiles apply --steps herdr-app-pjp-spaces --force`。spaces を
  pjp-spaces に替えると今の形になるもの (人が `layout.clone` で main を写し直した・中身は同じで保存し直した) は、⚠ にせずに引き取って書き直す
- 書かなかった実行で、herdr-app が layout を読めなかった理由のファイル (`layouts\pjp-main.error`、pjp-main を表示しているときは home の `layout.error`)
  があれば、pjp-main の行に ※ でその 1 行目を添える。`herdr-app status | Out-String` でも見られる
- 同梱の main に spaces を指す block (上の表の 2 つの形のどちらか) が無くなったら (herdr-app の形が変わった)、pjp-main は前のままにして ⚠ で
  知らせる。pjp-spaces と合わせて差し替え方を決め直す
- 同梱の mod `spaces` が変わったとき (herdr-app を上げた) は、dotfiles の pjp-spaces へ差を取り込む。写した元の同梱の spaces は
  `herdr-app/upstream/spaces/` に元のまま置いてあり (pjp-spaces の頭に写した元の herdr-app の版がある)、新しい同梱の spaces との 3-way で取り込む
  (手順は skill `pjp-hc-hub` の `references/spaces.md`)。印の計算と描き方の試験は `herdr-app/pjp-spaces.test.mjs` (`node --test`。CI の workflow
  `pjp-spaces` が流す)。取り込んだ版は、clone を進めて `dotfiles apply` で届く
- 0.1.19 から、同梱の main は Spaces を `sheet-side` (`props.part` が `spaces`) で描き、同梱の `spaces` を使わない。`spaces` は自分の layout から
  使える mod として同梱に残っているので、pjp-spaces は今までどおり同梱の `spaces` を元にする (`sheet-side` の Spaces の描き方は取り込まない。前と同じ
  見た目で出すため)。同梱から `spaces` が外れたら、元を決め直す
- 前の runner (claude-skills の clone から置いていた) が置いたものは、記録 (置き先のパスと sha256) ごと引き継ぐ: 置き先の中身が今の元と同じなら記録
  だけ、記録どおりの前の写しは上書きし、手で直したものは衝突で ⚠ (`--force` で上書き)。claude-skills の片付けの PR まで claude-skills にも写しが
  あるが、置くのはこの手順だけ (claude-skills の写しは置かない)
- dotfiles の clone に pjp-spaces が無い (clone が壊れている) ときは何もせずに ⚠ で知らせる。置いた後で無くなっても、置いたものに触らない (layout が
  mod を指しているので、片付けると sidebar が壊れる)
- mod.json の `place` が `none` でない mod は置かない (⚠。herdr-app は初めて見た mod を、place に従って表示中の layout へ差し込む)。mod.json は先に置く。
  同梱の main が無い (herdr-app をまだ起こしていない) ときは mod も置かずに ⚠ (一度起こしてから apply)
- 置き方の細部 (herdr-app が mod のフォルダに書く `gpui-kit.d.ts`・`jsconfig.json` は配らない・置き先の mod のフォルダがリンクなら触らない・元から
  消えたファイルは記録どおりなら消す) は [herdr-app の mod](#herdr-app-の-mod) と同じ。置いた後は `herdr-app status | Out-String` で errors が無いか、mod は
  `herdr-app check <mod のフォルダ>` ([herdr-app の mod](#herdr-app-の-mod) の見方) で確かめる

切り戻し (PowerShell):

```powershell
# 1. 表示を同梱の main に戻す (ctrl-shift-l で巡ってもよい)。runner は自分から pjp-main へ替え直さない。| Out-String で終わりまで待つ (上の「herdr-app の mod」)
herdr-app do layout.switch --name main | Out-String
# 2. 配ったファイルも外すなら (1 の後で)。runner は記録から「作った pjp-main が無い」と分かり、次の apply から mod も layout も置かない
$h = Join-Path $HOME '.config\herdr-app'   # HERDR_APP_HOME を置いていれば、その値
Remove-Item (Join-Path $h 'layouts\pjp-main.json')
Remove-Item -Recurse (Join-Path $h 'mods\pjp-spaces')   # 手でリンクにしていたら cmd /c rmdir で外す (先は消さない)
dotfiles check --steps herdr-app-pjp-spaces             # · で「mod も layout も置かない」と出る
```

- 1 だけなら pjp-main と mod は残り、apply は main が変わるたびに pjp-main を作り直す (表示は替えない)。`ctrl-shift-l` でいつでも pjp-main に戻れる
- 2 の後は、`--force` を付けても置き直さない (ほかの手順の衝突を解く `dotfiles apply --force` で、表示を替えない)。戻すときは、人が
  `herdr-app do layout.clone --name main --as pjp-main | Out-String` で main を写し直し (表示が pjp-main に替わる)、`dotfiles apply --steps herdr-app-pjp-spaces` で
  mod を置いて spaces を差し替える
- 逃げ道のキー (`ctrl-alt-shift-escape`) は、表示中の layout (pjp-main) と `keys.json` を `*.reset-<時刻>` へ退けて main に戻す。runner は 2 と同じく
  外したものとして扱う。戻すときは上の写し直しか、`layouts\pjp-main.json.reset-<時刻>` の名前を `pjp-main.json` に戻す (中身が記録どおりなら揃う)。
  dotfiles のキーは [herdr-app のキー](#herdr-app-のキー) のとおり `dotfiles apply --steps herdr-app-keys` で足し直す
- `layouts\.state\pjp-main.json` (pjp-main の clicks) は herdr-app のファイルなので消さない (herdr-app の決まり)。写し直すと main の clicks で写し直される

#### サイドパネルのタブ (pjp-sidebar-tabs)

pjp-main の左のサイドパネルの ConvTree・MQ・Spaces・Agents を、上端のアイコンのタブで切り替える (出すのはどれか 1 つで、縦いっぱいに出す)。選んでいる
タブはアイコン + 名前 (薄い地の角丸)、ほかはアイコンだけ (hover で名前)。Agents のタブには、確認の画面で止まっている (status が `blocked` の)
agent の数を、MQ のタブには要対応件数 (blocked/error な `mq-worker` + `pjp.mq` `state=action` または `pjp-mq-sidebar` が共有する異常 repo 数) を赤い丸の数の印で出す (0 なら出さない)。タブを描くのは dotfiles の mod `pjp-sidebar-tabs` (`herdr-app-mods` が置く)、layout を直すのは
`herdr-app-pjp-spaces`。ConvTree のタブの中身は [次節](#convtree-pjp-convo-tree)、MQ のタブの中身は [MQ サイドバー](#mq-サイドバー-pjp-mq-sidebar)。経緯は dotfiles-private の ADR 106
(`docs/adr/106_win_herdr_app_sidebar_tabs_*`)・ConvTree を足した ADR 144 (`docs/adr/144_win_herdr_app_convo_tree_*`)・MQ タブを足した ADR 195 (`docs/adr/195_pjp_mq_worker_dir_and_herdr_mq_sidebar_*`)。

```powershell
dotfiles check --steps herdr-app-mods,herdr-app-pjp-spaces   # 差を見る (何も書かない)
dotfiles apply --steps herdr-app-mods,herdr-app-pjp-spaces   # mod を置き、pjp-main の sidebar-lists をタブの stack にする
```

pjp-main の `sidebar-lists` (同梱の main では spaces と agents を縦に並べる column) を、herdr-app の layout の `stack` (子を 1 つだけ出し、上端に
header の mod を置く) にする。子 (spaces・agents の block) はそのままで、`pjp-convo-tree` が置けていれば頭に ConvTree の block (id は `convo`。
大きさなどの欄は spaces の block を写す) を足して `active` にし、`pjp-mq-sidebar` が置けていればその右 (`convo` が無ければ先頭) に MQ の block (id は `mq`) を足す。main の `sidebar-lists` のほかの欄 (0.1.19 からの `divider` など) は残す (stack は
子の間の線を描かない):

```json
{ "id": "sidebar-lists", "type": "stack", "active": "convo",
  "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
  "children": [ { "id": "convo", "…": "…", "content": { "mod": "pjp-convo-tree" } },
                { "id": "mq", "…": "…", "content": { "mod": "pjp-mq-sidebar" } },
                { "id": "spaces", "…": "…", "content": { "mod": "pjp-spaces" } },
                { "id": "agents", "…": "…", "content": { "mod": "sheet-side", "props": { "part": "agents" } } } ] }
```

(Agents の子は main のまま。0.1.18 までの main では `{ "mod": "agents" }`。)

- タブを押すと `layout.select {stack: "sidebar-lists", child}` で出す子を替える。選んだ子は herdr-app が clicks (`layouts\.state\pjp-main.json`) に
  残し、herdr-app を上げ直しても残る。runner はファイルの `active` をいつも同じ値 (ConvTree があれば `convo`、無ければ `spaces`) にし (main の子の
  並びが替わっても)、clicks に触らない。herdr-app はファイルの `active` が前と同じなら clicks の選んだ子を残すので、main が変わって pjp-main を
  書き直しても MQ タブを増減しても、選んだタブはそのまま
- ConvTree を足す apply (と外す apply) ではファイルの `active` が替わるので、herdr-app は clicks の選んだ子を捨て、前に Spaces・Agents を選んでいた
  人も ConvTree から始まる (herdr-app の `src/layout_sync.rs` の `forget_edited`。0.1.16 で確かめ、0.1.20 でも同じ)。その後に選んだタブは残る
- ConvTree・MQ を足すのは、タブにするときで、herdr-app の home に `mods\pjp-convo-tree\`・`mods\pjp-mq-sidebar\` が置けている (`main.js` があり、`mod.json` の `place` が
  `none`) ときだけ。置けていなければそのタブを足さず、pjp-main の行に ※ でわけを添える。前に作った pjp-main も、記録
  どおりなら次の apply で足す (`増えた node: convo` / `増えた node: mq`)。pjp-main を手で直していて書き直せないときに mod が無くなると、子は無い mod を指したままに
  なるので、※ がそう言う (mod を置き直すか、`--force` で外す)
- タブにするのは、herdr-app の home に `mods\pjp-sidebar-tabs\` が置けている (`main.js` があり、`mod.json` の `place` が `none`) ときだけ。置くのは
  `herdr-app-mods` (同じ order 98 で、名前の辞書順で `herdr-app-pjp-spaces` より先に流れる。on/off は `windowsHerdr`)。置けていなければ column の
  まま、pjp-main の行に ※ でわけを添える (layout から無い mod を指すと sidebar が壊れる)。check と dry-run は今の置き先で判定するので、まだ
  置いていない PC の初めの `dotfiles check` は ※ を出す (apply では、herdr-app-mods が mod を置いた後の続きでタブにする)
- 前に作った pjp-main (column の形) も、次の apply でタブにする (`変わった node: sidebar-lists`。clone し直さない・表示は替えない)。mod が無く
  なれば column に戻す。pjp-main を手で直していて書き直せない (衝突) ときに mod が無くなると、header は無い mod を指したままになるので、※ が
  そう言う (mod を置き直すか、`dotfiles apply --steps herdr-app-pjp-spaces --force` で column に戻す)
- タブにするとき、同梱の main に `sidebar-lists` (spaces と agents を子に持つ column) が無くなったら (herdr-app の形が変わった)、pjp-main は前の
  まま ⚠ で知らせる。タブにする所を決め直す
- 今どちらが出ているかは layout から読むので、ほかの手 (コマンドの `layout.select`・clicks の復元) で替わっても描き直しで追いつく。blocked の
  数も agent・terminal の状態が変わるたびに描き直る (timer は回さない)。sidebar を 160px 未満 (rail) に細めると、タブは小さなアイコンだけになり、数の印は
  点になる (数は hover で出る。rail から広げるのは sidebar の上の行 (0.1.19 からは `sheet-side` の top、0.1.18 までは brand) の sidebar のボタン)。折りたたんだ sidebar (44px) に収まるよう、
  rail のタブは 2 タブで一辺 20px (アイコン 14px)、3 タブで一辺 13px (アイコン 10px)、4 タブ以上で一辺 10px (アイコン 8px) にする
- キーでも切り替えられる: `Ctrl+Alt+←` で 1 つ左、`Ctrl+Alt+→` で 1 つ右のタブ (端で回らない)。keys.json の section `layout:pjp-main` が
  `pjp-sidebar-tabs.prev`・`.next` を mod に渡し、mod がタブを押したときと同じ `layout.select {stack: "sidebar-lists", child}` を打つ (runner の
  `herdr-app-keys` が書き足す。[herdr-app のキー](#herdr-app-のキー))。同じ `layout:pjp-main` の `Ctrl+Alt+↑↓` (`root-prev`・`root-next`) と
  `Alt+↑↓` (`item-prev`・`item-next`) もこの mod が受け、出ている子が ConvTree (`convo`) のときだけ `pjp-convo-tree` へ委譲し、他タブ表示中 (または
  stack 不在時) は既存の `space.prev` / `space.next`・`agent.prev` / `agent.next` を実行する。pjp-main を出している間、これらのキーは端末のプログラムに
  届かない。`Ctrl+Shift+B` でサイドバー自体を完全に非表示にしている間は、この mod も非表示になるため上下移動の 4 キーは発火しない (rail 最小化時は動く)
- Agents のタブを出していない間は、`pjp-sidebar-tabs` が agents の一覧の順 (`agent.next`・`agent.prev` が辿る順。prefix の小窓の `Shift+O`) を
  代わりに渡す。herdr-app は出ていない slot の mod を描かず、同梱の Agents の一覧 (0.1.19 からは `sheet-side` の agents の部分、0.1.18 までは
  mod `agents`。どちらも同じ並べ方) は描くときにだけ順を渡すため。並べ方は同梱の Agents の一覧の既定 (ピン留め → blocked → done → working →
  idle、同じなら新しく変わった順。並べ方を grouped にしていれば一覧の順) に寄せた (sub-agent の急ぎは親に寄せない)
- 置いた後は `herdr-app status | Out-String` で errors が無いか、mod は `herdr-app check <mod のフォルダ>` ([herdr-app の mod](#herdr-app-の-mod)
  の見方) で確かめ、`herdr-app shot <png> | Out-Null` で見た目を見る
- やめるときは、dotfiles の `herdr-app/mods/pjp-sidebar-tabs/` を外す PR を出す (merge の後の apply で、`herdr-app-mods` が置き先のファイルを消し、
  同じ apply の続きで `herdr-app-pjp-spaces` が `sidebar-lists` を column に戻す)。`--steps herdr-app-mods` だけを流さない (mod だけが消え、pjp-main が
  無い mod を指したまま残る)。`herdr-app-pjp-spaces` が途中で止まる (pjp-spaces が無い・`herdrHub` が off など) ホストでは、先に表示を main に戻して
  おく (上の切り戻しの 1)。すぐ見えなくするだけなら、表示を main に戻す

#### ConvTree (pjp-convo-tree)

pjp-main の左のサイドパネルの一番左の (既定で開く) タブ。Spaces (space の一覧) と Agents (agent と sub-agent の木) を合わせ、ハブの会話の
space から、その space のペイン、会話の agent が立てた子の space とそのペイン (孫も同じ) を 1 本の木に描く。描くのは dotfiles の mod
`pjp-convo-tree` (`herdr-app-mods` が置く)、タブにするのは `herdr-app-pjp-spaces` ([前節](#サイドパネルのタブ-pjp-sidebar-tabs))。経緯は
dotfiles-private の ADR 144 (`docs/adr/144_win_herdr_app_convo_tree_*`)。木の決まりの正本は `main.js` の頭のコメント。

```text
~/h                                        ← 根の群 (このマシンのハブ。ほかのマシンのハブは「<machine> · ~/h」)
▾ (T) TKT-1 ハブの題                        ← 会話の space の行 (根。背景を薄く塗る)。2 行目からは pjp-spaces と同じ
      t1 🌳[2]🔄                  hc/hub-1
  ├ ▾ [agent] Claude Code                ●  ← agent の端末のペイン (状態の印は同梱の agents と同じ)
  │   ├ ▾ (A) A dotfiles: 子の題             ← その端末を parent に持つ端末のいる space (子の space)
  │   │     <machine>/t11 🌱 ↑ TKT-1
  │   │   ├ ▭ pwsh
  │   │   └ [agent] Claude Code          ○
  │   └ ▸ (B) B infra: 子の題                ← 畳んだ行
  └ ▭ 問い                                  ← 問いのペイン (panel (まとめ) のペインは出さない)
▸ その他 5                                  ← どの ConvTree にも入らない space (既定で畳む。MQ 専用ワーカーの space は除く)
```

- 根 (会話) は、label `pjp.role=hub` の生きている端末 (`pjp mark name` が付ける) と、旧い形のハブ (`pjp.role` の無い、親の無い端末で、
  `pjp.role=child` の子がいるもの) に加え、それらの木に入っていない space のうち、`folder` が `~/h` の worktree (既定 `~/.herdr/worktrees/h/<名前>`、
  または `settings.json` の `worktrees.directory` 配下の `h/<名前>`) で、生きている端末が 1 つ以上あるもの (`pjp mark name` を打つ前の初期状態から
  載せる。本体の `~/h`・他 repo の worktree・端末がすべて終了した space は除く)。生きている親のいる端末は根にせず、親の下に入れ子にする。
  根の端末のいる space・該当する worktree の space を会話の space の行にし、マシンごとの群に分ける (このマシンが先。各群の中は `spaces()` 順)。
  端末のいる space は映っているペインの space (無ければ label `herdr.space`)。`settings.json` の `worktrees.directory` は `init()` で非同期に読み
  (`herdr-app check` の間は読まない)、既定の `~/.herdr/worktrees` は初回描画から同期的に効く
- space の行の下にその space のペインを tab の順に並べ、agent の端末のペインの下に、その端末を `parent` に持つ端末を作った順に入れ子にする。
  別の space にいればその space の行、ペインの無い端末 (`hc run --bg`・ペインの無い sub-agent) なら端末の行 (押すと `terminal.peek`)。1 つの
  space は木に 1 回だけ出す
- 親の無い space を寄せる。`herdr-app do space.new` で立てた端末には hc の `parent` が付かず (`hc run` で立てた端末は、打った端末が `parent`
  になる)、hc には後から `parent` を付ける手が無いので、そのままでは「その他」に落ちる。mod は次の順で寄せる:
  1. **明示の親** (label `pjp.parent`): hc の `parent` の無い端末に label `pjp.parent=<住所>` があり、その住所の端末が生きていれば、hc の `parent`
     と同じに扱う (その端末のペインの下に入れ子にする。別の space にいればその space の行、ペインの無い端末なら端末の行)。住所は hc の `parent`
     と同じ形 (herdr-app のいるマシンから見た住所。このマシンの端末は `t42`、WSL などほかのマシンの端末は `u24/t10`)。hc の `parent` があれば
     そちらが先。後から寄せるには `hc label u24/t10 pjp.parent=t42` と打つ
  2. **チケット ID**: 1 の後にもどの木にも入らない space のうち、生きている端末が 1 つ以上あり、チケット ID を持つもの (space の名前の頭の ID。
     `pjp mark name` と同じ形で `TKT-1431 aws (u24)` のように `TKT-n`・`WRK-TKT-n` と空白。名前に無ければ、space の中の生きている端末の label
     `pjp.ticket` で、1 種類のときだけ) を、同じ ID の `pjp.ticket` を持つ生きている `pjp.role=hub` の端末 (会話) がちょうど 1 つなら、その端末の
     ペインの下の子の末尾に子の space として入れる。0 個・2 個以上なら寄せない
  3. どちらでもない space は今までどおり「その他」

  寄せた space の行は、中が空の端末 (`bash` だけなど) で子の行が無くても出し、名前のホバーに「チケット ID TKT-1431 で t42 の会話の下に寄せた」の
  ように寄せ方を出す (rail では印のホバーの末尾)。2 行目の印 (`marks.js`) は hc の `parent` だけを見るので、`pjp.parent` で寄せた子に 🌱・↑ は付かない
- ハブの panel のペイン (mod `pjp-hub-panel`) は、`panes()` に mod の名前しか出ないので、同じ tab で端末のペインより前なら panel (まとめ) とみて
  木に出さず、後ろなら「問い」の行で出す (ハブはまとめを端末の左、問いを右に開く。問いは答えを待つ間だけ開くので、答え待ちの印になる)
- 字と行は、木の一番上の段 (根の行) と一段下より下の行とで大きさを分け、倍率を `main.js` の頭の定数 `SCALE` (`top`・`below`・`lead` (行間))
  の 1 か所で決める (アイコン・状態の印・2 行目からの印も字と同じ倍率)。根 (会話の space) の行は、背景を theme の accent を薄くした色にし、名前を太くして
  子の行と見分ける。選んでいる行 (今出している space の行と、キーボードのあるペインの行) は、theme の `blocked` (赤) の枠で囲む
- 見出し「ConvTree」の右端の `− 100% +` で、見る人ごとに木の字・アイコン・状態の印・行の高さを 10% ずつ (50%〜200%) 上げ下げする (`%` を押すと
  100% に戻る)。`SCALE` の `top`・`below`・`lead` にまとめて掛け、mod の localStorage に残す (壊れた値・範囲の外は 100%)。rail では出さない
- 空の端末の行は出さない。空の端末は、前面のプログラムが shell だけ (`terminals()`・`panes()` の `program.shell`) で、agent が動いておらず、
  最後の agent の控え (label `pjp.agent.last`) も、木に出す子 (子の space・子の端末) も無い端末 (子の space の最初の `fish`・ハブの tab の `pwsh` など)。
  `hc run --bg` の常駐の端末 (program が shell でない)・shell の中で shell でないコマンドが前面にいる端末 (nvim など)・program の分からない端末は出す
- 選び (今の space・キーボードのあるペイン) が替わったら (`Ctrl+Alt+↑↓` などのキー・押した・ほかの手で移った)、その行 (ペインの行、無ければ space の
  行) が見える所まで木をスクロールする。見えていれば動かさず、外れていれば最小だけ動かす。選びが替わらない間は動かさない (手のスクロールを引き戻さない)
- space の行の 2 行目 (会話の端末の address と ❓・🌱・🌳[N]・🔄・👀・🗑️・↑ 親の名札) と 3 行目からの解説動画の行は pjp-spaces と同じ計算
  (`marks.js`。herdr-app は mod のフォルダの外を import させないので、`pjp-spaces/marks.js` の写しを置く。直すときは pjp-spaces の方を直して
  写す。同じ中身かは試験と runner の試験が見る)。2 行目の右は space の branch (main・master と名前と同じものは出さない。ahead/behind は出さない)
- 最後の agent: 端末で agent が動いている間に、mod がその端末の hc の label `pjp.agent.last` に agent の program (key・name・icon・tint の
  JSON) を控える (2 秒ごと。ほかのマシンの端末にも付ける。`herdr-app check` の間は打たない)。agent を抜けて shell に戻った端末には、控えた
  agent のアイコンと名前を半透明で出し、後ろに「今は pwsh」のように今のプログラムを添える。控えるのは、herdr-app を起こしてから ConvTree の
  タブを一度出した後だけ (herdr-app は mod を、その slot を初めて出したときに起こす。一度出せば、ほかのタブを出している間も控え続ける)。
  ほかのタブを選んだまま herdr-app を上げ直し、ConvTree を出さないうちに agent を抜けた端末には、控えが無い
- 押すと、space の行は `space.select`、ペインの行は `pane.focus`。行の頭の `▾`・`▸` で畳み、畳みは mod の localStorage に残る。sidebar を
  160px 未満 (rail) に細めると、space の色の印と agent の状態の印だけを縦に並べる (名前と会話の印は hover。群の見出しは出さず、その他の節も
  畳まずに並べる)
- キーボード上下移動 (ConvTree タブ表示中のみ、`pjp-sidebar-tabs` 経由で `nextCommand()` に届く。[herdr-app のキー](#herdr-app-のキー)):
  - `Ctrl+Alt+↑`・`Ctrl+Alt+↓` (`root-prev`・`root-next`): 開いている群 (rail 時は全群、「その他」節は開いているときのみ) の最上位 space の間を上下端ループで移る (`space.select`)。子・孫 space にいるときは上 (`↑`) で親の root、下 (`↓`) で次の root へ移る
  - `Alt+↑`・`Alt+↓` (`item-prev`・`item-next`): 表示中のペイン行 (rail 時は agent ペインのみ) と、配下に表示対象のペイン子行が無い space 行 (畳み・空・`sub` のみ) の間を上下端ループで移る (`pane.focus` / `space.select`)。展開中で表示ペインを持つ space 行は `Alt+↑` での行き詰まりを防ぐため対象外にし、`sub` 行 (ペインの無い端末) は `terminal.peek` ポップアップが勝手に開くのを避けるためスキップする。隠している `panel (まとめ)` ペイン等にフォーカスがあるときは同じ space の最初の表示ペインを現在位置とみなす
  - `Ctrl+Shift+B` でサイドバー自体を完全に非表示にしている間は `pjp-sidebar-tabs` も非表示となるため、これら 4 キーは発火しない (rail 最小化時は動作する)
- `pjp.role=mq-worker` の端末のみ (と `space.new` 既定の空 shell) がいる MQ release ワーカー専用の space は、「その他」とチケット ID 寄せの対象から除外する (MQ タブ専任。`pjp-spaces` の全 space 一覧にはそのまま残る)
- 置いた後は `herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-convo-tree | Out-String` で確かめ、`herdr-app shot <png> | Out-Null` で
  見た目を見る。試験は `node --test win/herdr-app/pjp-convo-tree.test.mjs` (CI の `pjp-spaces`)

#### MQ サイドバー (pjp-mq-sidebar)

pjp-main の左のサイドパネルの 2 番目 (`convo` の右) のタブ。`pjp mq status --json` のキュー状態と、herdr-app のライブ状態 (`terminals()`・`spaces()`・`panes()`・`focused()`) から紐づく release 専用ワーカー (`pjp.role=mq-worker`・`pjp.mq.repo=<slug>`) の space・ペイン・端末を合成して表示する。描くのは dotfiles の mod `pjp-mq-sidebar` (`herdr-app-mods` が置く)、タブにするのは `herdr-app-pjp-spaces` ([サイドパネルのタブ](#サイドパネルのタブ-pjp-sidebar-tabs))。経緯は dotfiles-private の ADR 195 (`docs/adr/195_pjp_mq_worker_dir_and_herdr_mq_sidebar_*`)・ADR 198 (`docs/adr/198_pjp_mq_worker_auto_cleanup_and_sidebar_*`)。

- データ源は shell を通さない `exec("pjp", ["mq", "status", "--json"])` (5 秒ごとの定期ポーリング + 操作直後の即時再取得 + 手動更新ボタン)。`herdr-app check` の間 (`checking()`) は一切実行しない。取得に失敗しても前回の状態を保ちつつエラーバナーを出して落ちない
- アクティブな repo (pause・遮断器・占有札・`release_activity`・pending merges/releases・読込エラー・`bad_lines`・`mq-worker` のいずれかがある repo) を上に展開表示し、idle な repo は下の「idle N」(既定畳み) にまとめる。占有札から離れた完了済み `mq-worker` だけが残る repo は `[ワーカー稼働中]` にせず、控えめな `[ワーカー残置 N]` とワーカー行の `完了` 表示で区別する (`status` 未読込時は安全側で完了扱いしない)
- 各 repo に安全な直接操作ボタン (`pause`・`resume`・`flush` (train release 待機時のみ)・`tick`・`prune` (片付け可能なワーカーがある時のみ)) を置き、検証済み repo slug に対し `exec("pjp", ["mq", "<subcmd>", "--repo", "<slug>"])` を直接実行する。完了済み (または `error` かつ占有札無し・`pjp.asking` 無し) のワーカー行には手動クローズ `×` ボタンを出し、検証済み端末住所に対し `exec("pjp", ["mq", "prune", "--terminal", "<addr>"])` で安全に端末と空 space を閉じる (`submit` と `cancel` は誤操作防止のため入れない)。実行中は二重押下をロックし、完了後に結果フィードバックと即時再取得を行う
- PR リンクは http/https のみ既定ブラウザへ開き (`cx.open_url`)、配下の `mq-worker` の行は space で `space.select`・ペインで `pane.focus`・ペイン無し端末で `terminal.peek` を実行する
- repo 側の異常件数 (error・paused・遮断器) を `setShared("pjp.mq.attention", n)` で共有し、`pjp-sidebar-tabs` の MQ タブ赤バッジに反映する
- 置いた後は `herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-mq-sidebar | Out-String` で確かめる。試験は `node --test win/herdr-app/pjp-mq-sidebar.test.mjs` (CI の `pjp-spaces`)

#### 要判断トレイ (pjp-attention-tray)

pjp-main の左のサイドパネル下部 (`sidebar-lists` 直下・`sidebar-footer` 直上、ブロック id `sidebar-attention`) に全タブ共通で出す「要判断」トレイ。どのサイドバータブ (`ConvTree` / `MQ` / `Spaces` / `Agents`) を開いていても同じ場所で人の判断が必要な案件に気付ける。描くのは `pjp-attention-tray` (`herdr-app-mods` が置く)、layout に挿入するのは `herdr-app-pjp-spaces`、0 件時の自動非表示・件数別リサイズと MQ 状態取得は常時マウントの `pjp-sidebar-tabs` が担う。経緯は dotfiles-private の ADR 196 (`docs/adr/196_*`)。

- 検知対象 (優先度順・同一端末は 1 行に統合し併発情報をバッジと tooltip に載せる):
  1. `pjp.asking` ラベルが付いた生きている端末 (ハブの問い・`mq-worker` の判断待ち等)
  2. `error` / `blocked` なエージェント端末 (ハブ・子・`mq-worker`・一般エージェント問わず全会話横断)
  3. `pjp.mq` 要対応 (`state="action"` の端末、および `pjp mq status --json` の `error`・`release_breaker`・`merge_breaker`・`paused` な repo)
  4. `mq-worker` 判断待ちフォールバック (`pjp.role=mq-worker`・`pjp.asking` / `pjp.finished` 無し・`done`/`idle` で、当該端末が `creating_bump_pr` の release lease を保持したまま 45 秒以上滞留している場合のみ)
- 2 ブロック独立スクロール分離:
  - 上段「MQ 要判断」: `pjp.role=mq-worker` 端末から出た全種別 (`asking` / `error` / `blocked` / `mq-action` / `mq-stalled`)、他端末の `pjp.mq state="action"`、および `pjp mq status --json` 由来の repo 異常 (`mq-repo`)
  - 下段「会話の要判断」: 上記以外の通常会話の `asking` / `error` / `blocked`
  - 片方のみ 1 件以上のときは該当ブロックだけを表示し、両方 1 件以上のときは独立した 2 つの `ScrollHandle` でスクロールする
- 0 件時は `layout.hide({ id: "sidebar-attention" })` で縦幅消費 0px に自動非表示、1 件以上で `layout.show` + `layout.resize` で自動表示・伸縮する (単一ブロック上限 184px、2 ブロック同時表示時は上限 282px)。rail 幅 (160px 未満) では高さ 36px の `!N` コンパクトバッジを出し、ホバーで MQ → 会話の順に分けた一覧を要約表示、クリックで MQ 項目があれば MQ 最優先項目へ (無ければ会話最優先項目へ) ジャンプする
- 起動中のドラッグ調整:
  - トレイ上端ハンドルを上下にドラッグするとトレイ全体の高さを変更し、`shared("pjp.attention.height")` へ永続化する (ダブルクリックで自動高さへ復帰)。`pjp-sidebar-tabs` は手動設定値を尊重し、0 件非表示と rail (36px) だけを常に優先する
  - 2 ブロック同時表示時の境界ハンドルを上下にドラッグすると MQ / 会話の占有率を変更し、`shared("pjp.attention.mqRatio")` へ永続化する (両ブロック最低 1 行分を常に保証、ダブルクリックで既定比率へ復帰)
- 各行クリックで、端末項目は `space.select` + `pane.focus` (ペイン無しは `terminal.peek`)、MQ repo 異常は `layout.select` で `MQ` タブへ即ジャンプする
- 置いた後は `herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-attention-tray | Out-String` で確かめる。試験は `node --test win/herdr-app/pjp-attention-tray.test.mjs` (CI の `pjp-spaces`)

#### 履歴ナビゲーション (pjp-nav-history)

pjp-main の `work` 末尾にある既存の 8px 空行 `work-bottom` の中に透明・無枠のブロック (`nav-history`) として常駐配置する、マウスサイドボタン (`back` / `forward`) による Space 単位の会話履歴ナビゲーション (旧版 `main.json` で `work-bottom` が無い場合は `work` column 末尾に `size: { px: 0 }` でフォールバック挿入)。サイドバーの外に常時マウントされるため、`Ctrl+Shift+B` でサイドバーを完全非表示にしている間も見た目変化 0px のまま動作する。描くのは `pjp-nav-history` (`herdr-app-mods` が置く)、layout に挿入するのは `herdr-app-pjp-spaces`。設計は dotfiles-private の `docs/superpowers/specs/2026-12-30-herdr-nav-history-design.md`。

- `on_window_mouse_up("back", ...)` / `on_window_mouse_up("forward", ...)` でウィンドウ全体 (端末ペイン上を含む) のマウスサイドボタン解放を受動的に受け取り、Space 単位のブラウザ型履歴スタックを 1 つ前 / 1 つ先へ `space.select` で連続移動する (`nextCommand()` の `back` / `forward` (`pjp-nav-history.back` / `pjp-nav-history.forward`) も受け付ける)
- `focused()?.space` (ペイン不在時は `spaces()` の `active` 要素) の変化だけを監視するため、同一 Space 内のペイン移動・タブ切替・再フォーカスでは履歴を重複させない
- すでに閉じられた・削除済みの Space (現在の `spaces()` に存在しない ID) は自動でスキップして次の有効な Space へ移動する
- 自分の `space.select` による非同期フォーカス反映は `inFlight` キューで照合するため、連続クリック中でも「進む」履歴を切り捨てず、手動で別の Space へ移動したときだけ現在位置より先の「進む」履歴を切り捨てて末尾に追加する
- 履歴は `localStorage` (`pjp.navHistory.spaces.v1`) に最大 100 件まで永続化し、mod リロードをまたいでも維持する (破損データ・範囲外 index は安全に初期化・クランプ)
- 置いた後は `herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-nav-history | Out-String` で確かめる。試験は `node --test win/herdr-app/pjp-nav-history.test.mjs` (CI の `pjp-spaces`)

## 配る

Windows の runner の手順 `files` (order 90) が、runner の clone の `win/` から `manifest.toml` のファイルを Windows 側へ配る
([runner](#runner-windows-の側で確かめて揃える))。

```powershell
dotfiles --self-update apply             # clone を進めてから、配る手順も含めて揃える
dotfiles apply --steps files             # 配る部分だけ
dotfiles apply --dry-run --steps files   # 判定だけ見る
```

- 記録は `%LOCALAPPDATA%\dotfiles\state\windows-files.deployed.json`
- 配るのは runner の clone の作業ツリー。commit していない変更も配られる
- 置いたファイルをアプリが読み直すとは限らない。書き換えたときは manifest の `hint` が出る
  (Orca なら「設定 → キーボードショートカット → ディスクから再読み込み」)

## ファイルを足す

1. `win/<アプリ>/` に置く。今の設定から始めるなら Windows 側からコピーする
2. `manifest.toml` に `[[files]]` を 1 つ足す
3. `dotfiles manifest` で検証し、`dotfiles apply --dry-run --steps files` で判定を見る
4. commit して、Windows で `dotfiles --self-update apply`

```toml
[[files]]
src = "orca/keybindings.json"                  # win/ からの相対パス
dst = "%USERPROFILE%/.orca/keybindings.json"   # Windows 側の置き先
hint = "Orca の設定 → キーボードショートカット → 「ディスクから再読み込み」"   # 任意
```

- `dst` は `%USERPROFILE%` / `%APPDATA%` / `%LOCALAPPDATA%` のどれかで始める。区切りは `/`
- 書けるキーは `src` / `dst` / `hint` / `base` (と、前の名残の `runnerHint`。書けば `hint` の代わりに出す) だけ。`..` と `\` は書けない
- `hint` には runner の手 (dotfiles apply の手順の名前と、on/off を決めるホストの値の `[tools]`) を書く
- `base = "nix"` の表だけ、`src` は repo 直下の `nix/` からの相対パスになる (既定は `"win"`)。Linux の home-manager も同じファイルを
  読むときに使う (home-manager からは `nix/` しか見えないので、1 か所は `nix/` に置く。今は herdr-app・herdr-core の固定した版の `releases.json` と、
  [starship](#starship) の `starship.toml`)。`src` は `win/` の外なので、[`.github/workflows/win-runner.yml`](../.github/workflows/win-runner.yml) の
  `paths` にも足す (runner が読むファイルを変えた PR で、runner の CI を流す)
- 大文字小文字だけが違う `dst` は重複として止まる (Windows では同じファイル)
- 今の設定をそのまま取り込んだなら、1 回目は「同じです」になり記録だけが作られる
- manifest から消したファイルは Windows 側から消さない

## 衝突したら

Windows 側でファイルが変わっていた (アプリの設定画面で変えた、など) と、上書きせずに diff を出し、その手順の行を ⚠ にする
(ほかの手順は進む)。

```powershell
# Windows 側の変更を残す: win/ へ取り込んで流し直す (中身が揃うので記録だけ更新される)
Copy-Item $env:USERPROFILE\.orca\keybindings.json $HOME\ghq\github.com\pollenjp\dotfiles\win\orca\keybindings.json
dotfiles apply --steps files
git -C $HOME\ghq\github.com\pollenjp\dotfiles add win/orca/keybindings.json   # commit して PR に

# repo 側で上書きする
dotfiles apply --steps files --force
```

判定は「前回ここへ置いた中身の sha256」(`%LOCALAPPDATA%\dotfiles\state\windows-files.deployed.json`)
と比べて行う。置き先が記録どおりなら、変えたのは repo 側なので黙って上書きする。

置いた記録が無いのに、repo と違う中身の置き先が既にある (初めて配るマシンで、アプリが作っていた・
手で設定してあった) ときも衝突になり、「置いた記録が無く」と出る。手で同じ設定をしてあっても、id や
書式が違えばバイト列は揃わない ([PowerToys](#powertoys) など)。diff を見て、違いがそれだけなら
`--force` で上書きしてよい。

書き換えて使うファイル (子の運用ルール、dotfiles-private の無いホストの `mq.toml`) は決め方が違う ([子の運用ルールの既定](#子の運用ルールの既定-child-rulesmd)・[pjp mq の手元設定](#pjp-mq-の手元設定-mqtoml))。

## winget

dotfiles の Windows の道具は **winget 1.30 以降**を前提にする。1.30 で portable の入れ方が変わり (昇格した会話からの user スコープの portable を
`0x8A15007D` で断る・symlink を作れないときは置き場所に別名の hardlink を作って PATH に足す)、winget の portable の道具は昇格した会話では入れずに止まる
([winget の portable の道具](#winget-の-portable-の道具))。新しく入れた Windows の winget は古いことがあり (入れたての Windows 11 で
v1.11.510 を見た)、Microsoft Store が使えない・止められた PC (会社の PC など) では Store の自動の更新でも上がらない。そこで runner の手順 `winget`
(order 6。bootstrap の次で、winget を使うほかの手順より先) が、winget 自身を固定した版以上に揃える
(dotfiles-private の ADR 121 (`docs/adr/121_win_winget_pin_*`))。

```powershell
Install-WinGet -Check   # 固定した版以上か (0 = 揃っている、1 = 古い、3 = 入っていない)
Install-WinGet          # 古ければ固定した版に上げる (dotfiles apply --steps winget と同じ)
Install-WinGet -Force   # 固定した版と同じでも落として入れ直す (流れを確かめるため。新しい版なら何もしない)
```

| すること | 中身 |
| --- | --- |
| 取得元 | GitHub の `microsoft/winget-cli` の Release `v<固定した版>` の `Microsoft.DesktopAppInstaller_8wekyb3d8bbwe.msixbundle` (約 220 MB) と `DesktopAppInstaller_Dependencies.zip` (約 100 MB)。Microsoft Store は使わない |
| 確かめ | 2 つの SHA-256 を `win/pins.json` (`tools.winget.releases.<版>`。`Get-WinGetRelease` が読む) の値と比べ、違えば何も入れずに止まる。msixbundle は Microsoft の署名も Windows が確かめる |
| 依存 | zip の中のこの CPU (x64・arm64) の `Microsoft.VCLibs.140.00`・`Microsoft.VCLibs.140.00.UWPDesktop`・`Microsoft.WindowsAppRuntime.1.8` のうち、入っている framework の版が足りないものだけを `-DependencyPath` に渡す |
| 入れ方 | `Add-AppxPackage -Path <msixbundle> -DependencyPath … -ForceApplicationShutdown` をこのユーザーに。管理者に昇格しない (UAC を出さない)。`-AllUsers`・`Add-AppxProvisionedPackage` は使わない (Release の License の xml は要らない)。Appx の cmdlet は PowerShell 7 から読めないことがあるので、いつも System32 の Windows PowerShell に打たせる |
| 下げない | `winget --version` が固定した版以上なら何もしない (Store が上げた新しい版・preview もそのまま。`-Force` でも下げない) |
| 入れられないとき | CPU が x64・arm64 でない・`curl.exe` が無い・固定した版の SHA-256 が表に無いときは、何もせずに知らせる (締めの行は「→ ※ の手順で直す」)。`Add-AppxPackage` が落ちたら HRESULT を出し、`0x80073CFF` (サイドロードを方針で止めた PC の見込み) などには直し方を添える |

- 入れる・上げるときは、動いている winget とアプリ インストーラーが終わる (`-ForceApplicationShutdown`)。別の端末で winget を打っている間は流さない
- 落とす先は `github.com` と `release-assets.githubusercontent.com` (proxy で止めている PC では落とせない)
- PSGallery の `Microsoft.WinGet.Client` の `Repair-WinGetPackageManager` は使わない (module を PSGallery から入れる手が増え、落とした物の SHA-256 を
  dotfiles で固定できない。落とす先は同じ GitHub の Release)

### winget の固定した版を上げる

固定した版は**下限**で、winget の新しい版を追いかけない (Store が使える PC は Store が上げる)。上げるのは次のときだけ:

- dotfiles の道具が新しい winget の動きを前提にするとき (1.30 の portable の入れ方のように)。その道具の直しと同じ PR で上げる
- 固定した版より古い winget に、直したい不具合・脆弱性が見つかったとき

上げる版は、GitHub の Release の版から、出てから日の経ったもの (依存の更新の猶予。7 日を目安。急ぐときはユーザーが決める) を選び、`-preview` の版は
選ばない。新しい版の知らせ (`pin-updates`) には載せていない (追いかけないため)。

1. 上げる版の 2 つの物の SHA-256 を GitHub の API の digest で読む (Release の `<物>.txt` にも同じ値がある):

   ```sh
   gh api repos/microsoft/winget-cli/releases/tags/v<版> \
     --jq '.published_at, .prerelease, (.assets[] | select(.name | test("msixbundle$|Dependencies.zip$")) | "\(.name) \(.digest)")'
   ```

2. `win/pins.json` の `tools.winget` (`version` と `releases.<版>` の `bundle`・`dependencies`) を変える (古い行は消してよい)。
   `Install-WinGet.Tests.ps1` の `$V` も変える
3. 依存の zip の中の形 (`<arch>/<Name>_<Version>_<arch>.appx`) と依存の名前が変わっていないかを、Release の `DesktopAppInstaller_Dependencies.json` で見る
   (変わっていれば `Get-WinGetDependencyEntries` を直す)
4. 試験 (`Install-WinGet.Tests.ps1`) を流し、Windows で `Install-WinGet -Check` と `Install-WinGet` (古い PC で) を打って確かめる
5. 前提にする版を上げたなら、この節の頭と、前提を見ている道具 (winget の portable の道具の共通の枠の 1.30 の見分け) も合わせる

## winget の portable の道具

winget の portable (zip の中の portable か、portable の exe。管理者無しで `%LOCALAPPDATA%\Microsoft\WinGet\Packages` の下に入る) で入れる道具は、
共通の枠 `winget/WingetPortable.ps1` で固定した版に揃える (dotfiles-private の ADR 122 (`docs/adr/122_win_winget_portable_frame_*`))。道具ごとの
`Install-<道具>.ps1` は、道具の表 (hashtable) と、要るときだけの custom の関数を持つ薄い入口で、引数 (`-Version`・`-Check`・`-IfMissing`)・終了コード
(0 揃っている・1 差がある・3 入っていない・2 確かめられない)・出力の形 (状態の表と締めの行) は道具によらず同じ。

| 道具 | 入口 | 表のほかに持つもの |
| --- | --- | --- |
| fzf | `fzf/Install-Fzf.ps1` | MSI の fzf を見る (表の `Msi`) |
| ghq | `ghq/Install-Ghq.ps1` | (なし) |
| starship | `starship/Install-Starship.ps1` | MSI の starship を見る (表の `Msi`) |
| mise | `mise/Install-Mise.ps1` | manifest の依存 (VCRedist) を入れない (表の `InstallArguments` に `--skip-dependencies`) |
| ntn | `ntn/Install-Ntn.ps1` | (なし) |

winget 自身 (`winget/Install-WinGet.ps1`) は msixbundle で、枠に入れない。Claude Code と Codex CLI は winget でなく GitHub の release から入れる
([Claude Code](#claude-code)・[Codex CLI](#codex-cli))。

流れ (`Invoke-WingetPortable`)。() の中は道具が足せる custom の口で、表の `Hooks` に関数の名前を書く:

```text
① 入口             Install-<道具>.ps1 が道具の表を渡す。枠が既定の値で埋める (知らない key は止める)
② 打ってよいか     見張り: MSI の道具 (Msi)・道具の見張り (Holds)・昇格した会話 (winget 1.30 以降)
③ 状態を読む       置き場所の exe と版・winget の版の一覧と pin・PATH で引かれるもの・動いている exe・winget の版と昇格 (ReadState・PathKind)
④ することを決める install / change / relink / none (Reinstall)・直る差と直らない差 (Drift・Manual)・止める理由 (Blocker)
⑤ winget を打つ    取得を確かめ (download)、pin を外し、外して入れ、pin を足す (BeforeWinget・AfterWinget)
⑥ 表と終了コード   状態の表 (RowsBeforePath・RowsAfterPath・Notes)・締めの行 (Verdict)・終了コード
```

表の key と custom の口の中身は `WingetPortable.ps1` の頭に書いてある。揃える流れは [ntn](#ntn) の「揃えるときにすること」のとおり (取得を確かめてから
外して入れ、pin を足し、読み直す)。

### 昇格した PowerShell では入れない

winget 1.30 は、昇格した会話 (UAC で昇格した PowerShell・管理者として実行した端末。token の `TokenElevationType` が Full) から user スコープの portable を
入れる・外すのを `0x8A15007D` で断る (dotfiles-private の ADR 120 (`docs/adr/120_codex_cli_without_uac_*`))。どの portable の道具も、入れる・入れ替える・
入れ直すときに、会話が昇格していて winget が 1.30 以降なら、winget を打たずに止まる:

- `-Check` の表に「⚠ 昇格した PowerShell では winget が <道具> を入れない」と打ち直し方の ※ が出る。締めの行はその 1 行 (「→ ※ の手順で直す」) だけで、
  終了コードは入っていなくても 1 (runner が `-IfMissing` で入れにいかない)
- runner (`dotfiles apply`) は入れずに知らせる。昇格していない PowerShell (デスクトップの普通の端末) で流し直す
- pin を足す・外すだけなら止めない (winget 1.30.310 で、昇格した会話からの `winget pin add` が通ることを確かめた)。UAC の分かれていない管理者
  (Administrator・UAC が off) は昇格した会話に当たらない (winget も断らない)。見分けは winget と同じ (`Runtime::IsRunningWithNonDefaultFullToken`)
- winget の版が読めなければ、止めずに打ってみる。token を読めない (`Add-Type` が方針で止められたなど) ときも昇格していないとして打つ (管理者の
  ロールで代えると、UAC が off の管理者を昇格したと見誤って入れられなくなる)。`0x8A15007D` で落ちたら (pin を足す・外すのを断られたときも)、昇格して
  いない PowerShell で打ち直す行を添える

### PATH の形

winget は portable を入れると、`WinGet\Links` に symlink を置く (開発者モードが on のときなど) か、symlink を作れなければ置き場所 (exe のディレクトリ) を
ユーザーの PATH に足す。manifest に `ArchiveBinariesDependOnPath: true` がある道具 (前の herdr) は、開発者モードでも symlink を作らず、置き場所を PATH に足す。`-Check` の「PATH の <コマンド>」は、どちらも winget の portable のものとして読み、どちらの形かを括弧で添える
(`(WinGet\Links の symlink)`・`(置き場所)`)。ほかのものが先に引かれる・入っているのに見つからないときは ⚠ と直し方の ※ を出す (揃える手順では直らない)。
PATH は `.exe` のほか `.cmd`・`.bat`・`.ps1` も、PowerShell と同じくディレクトリの順に見る。

`WinGet\Links` のものは、symlink の指す先も読む。指す先がその道具の置き場所の外 (同じ名前のコマンドを持つほかのパッケージ。前の herdr の
`Herdr.Herdr.Preview` など) なら winget の portable のその道具とは読まず、「PATH の <コマンド>」に `<Links のパス> → <指す先>` と出して ⚠ にする。
直し方の ※ は、指す先を入れたパッケージを `winget uninstall` で外すか symlink を消す (`WinGet\Links` をユーザーの PATH から外すと、winget の portable の
どれもが引けなくなるので勧めない)。指す先が読めなければ、今までどおり `(WinGet\Links の symlink)` と読む。

### 道具を足す

1. `win/pins.json` の `tools.<道具>` (`kind: "winget"`・`package_id`・`version`) を足し、`win/<道具>/Install-<道具>.ps1` をほかの入口 (`ghq/Install-Ghq.ps1` など) を写して作る。変えるのは頭の説明・ツール名・道具の表 (`Get-<道具>Tool`)。`WinPins.ps1` と枠を探す頭の数行と、末尾の入口の数行はそのまま写す
2. 版の知らせ (runner の `pin-updates`・WSL の `check-winget-version.sh`) と依存の更新の skill、および OpenTofu (`win/tofu/modules/base/locals.tf`) は `win/pins.json` の `tools.<道具>` を読む
3. winget の manifest (`microsoft/winget-pkgs` の `manifests/<頭の字>/<発行元>/<名前>/<版>/<ID>.installer.yaml`) に依存 (`Dependencies`) があり、それを
   入れる道具は、表の `InstallerType` を `$null` にする。winget は `--installer-type` を依存の解決にも効かせ、burn しか無い `Microsoft.VCRedist.2015+.x64`
   などに合うインストーラーが無くなって `0x8A150104` で落ちる (前の herdr の manifest がこの形)。依存を入れない道具 (`InstallArguments` に `--skip-dependencies`。codex) は名指ししてよい。
   MSI のある道具 (fzf・starship) は portable を名指しし、表の `Msi` で MSI を見張る
4. 試験 `Install-<道具>.Tests.ps1` は、表の値 (版の拾い方・exe の置き場所・見出しと締めの行の字) と custom の関数を確かめる。流れ・見張り・終了コードの
   決まりは枠の試験が見る
5. `manifest.toml` に入口を足し (枠は足してある)、`powershell/dotfiles.ps1` に `Install-<道具>` を、runner の `runner/src/steps/ps1.rs` に手順を足す
   (`output_fixes` に `elevated_fix!`。runner の試験が、入口と枠の字を突き合わせる)。依存の更新の拡張 (`.claude/skills/pjp-dotfiles-deps/`) にも足す

### WingetPortable.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存し、Windows PowerShell 5.1 と PowerShell 7 の両方で動く書き方にする
- 入口が dot-source する ps1 で、PowerShell の module (`.psm1`) にしない (試験が dot-source した後に `Invoke-Winget` などを差し替えて流れを確かめる。
  module の中の呼び出しは module の関数を引き、差し替えが効かない。`Import-Module` は開いたままの PowerShell に古い module を残しうる)
- 表は `Complete-PortableTool` が既定の値で埋めてから使う (StrictMode では、hashtable に無い key を `.` で読むと例外になる)。custom の口が返す行も
  hashtable で、添字で読む。口が返した `$null` は除く (`return $null` も 1 つの値になり、`@()` で包むと数に入る)
- パスは `\` で切る (`Get-PortableParent`)。`Split-Path` は Linux の pwsh で `/` に組み直すので、試験と字がずれる
- 副作用の無い関数と、winget とプロセスを偽物に差し替えた流れ (見本の道具の表で、custom の口と見張りまで) は `winget/WingetPortable.Tests.ps1` で
  確かめる (Linux の pwsh)。本物の `Get-PortableState` も、葉 (ファイルの有無・winget・PATH・symlink・昇格) だけを偽物にして流し、読んだ値の入り先と
  custom の口が受け取るものを見る。枠を使う入口を全部、配った写しの形 (隣の枠) と clone の形で起こし、枠が無ければ終了コード 2 で止まることも見る:

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/winget/WingetPortable.Tests.ps1
  ```

- 状態の表の見出し (`<Name> (winget の <PackageId>`)・締めの行 (`→ <Command> で入れる`・`→ <Command> で揃える`・`→ ※ の手順で直す`)・見張りの行
  (`MSI の <Name> (machine スコープ) が入っている`・`昇格した PowerShell では winget が <Name> を入れない`) は、runner の `runner/src/steps/ps1.rs` が
  読む。runner の試験 (`scripts_carry_the_phrases_the_runner_reads`) は、枠の字の `$($Tool.Name)`・
  `$($Tool.Command)`・`$($Tool.PackageId)` を入口の表の値に替えてから突き合わせるので、この 3 つはこの形のまま書く (変えるときは向こうも直す)
- `Invoke-Winget` の本文は `openssh/Install-OpenSSH.ps1` と同じ ([Install-OpenSSH.ps1 を書くときの注意](#install-opensshps1-を書くときの注意))
- winget やプロセスに触る本物の部分は、実機で `-Check` と本番を打って確かめる

## winget のアプリ

`winget-app/Install-WingetApp.ps1` は、版を固定しない winget のアプリを、入っていなければ入れる。runner の手順はアプリごとに 1 つで、道具の switch も
アプリごと (`almost`・`all` で on、`minimum` では off)。見る source は既定で `winget` (winget-pkgs) で、そこに無いアプリ (LINE) だけ Microsoft Store の source
(`msstore`) を見る (`-Source msstore`)。1Password CLI (`op`) だけは別の switch を持たず、op-reason と同じ `onePassword` で入れる (WSL の op の wrapper が
Windows の `op.exe` を起こすので)。

| 手順 | アプリ | winget の ID | 道具の switch | 入れ方 |
| --- | --- | --- | --- | --- |
| `everything` | Everything (ファイル名の検索) | `voidtools.Everything` | `windowsEverything` | machine スコープ (UAC の確認が出る) |
| `7zip` | 7-Zip | `7zip.7zip` | `windowsSevenZip` | machine スコープ (UAC の確認が出る) |
| `notion-app` | Notion (デスクトップ版) | `Notion.Notion` | `windowsNotionApp` | user スコープ (UAC は出ない) |
| `discord` | Discord | `Discord.Discord` | `windowsDiscord` | user スコープ (UAC は出ない) |
| `obs-studio` | OBS Studio | `OBSProject.OBSStudio` | `windowsObsStudio` | machine スコープ (UAC の確認が出る) |
| `slack` | Slack | `SlackTechnologies.Slack` | `windowsSlack` | user スコープ (UAC は出ない) |
| `firefox` | Firefox (日本語版) | `Mozilla.Firefox.ja` | `windowsFirefox` | nullsoft の machine スコープ (UAC の確認が出る)。入れた後は Firefox が自分で上がる |
| `google-drive` | Google Drive (パソコン版。Google Drive for desktop) | `Google.GoogleDrive` | `windowsGoogleDrive` | exe の machine スコープ (UAC の確認が出る。user スコープのインストーラーは無い)。入れ終えても起動しない。入れた後は Drive が自分で上がる |
| `gemini-desktop` | Gemini (デスクトップ版) | `Google.GeminiDesktop` | `windowsGeminiDesktop` | nullsoft の user スコープ (UAC は出ない)。入れた後は Gemini が自分で上がる |
| `screentogif` | ScreenToGif | `NickeManarin.ScreenToGif` | `windowsScreenToGif` | winget が選ぶ (machine スコープの MSI なら UAC の確認が出る。MSIX なら出ない) |
| `voicemeeter` | Voicemeeter Banana (仮想の音声のミキサー) | `VB-Audio.Voicemeeter.Banana` | `windowsVoicemeeter` | machine スコープ (UAC の確認が出る)。使えるのは再起動の後 |
| `rufus` | Rufus (USB にイメージを書く) | `Rufus.Rufus` | `windowsRufus` | exe の portable (このユーザーに入る。UAC は出ない)。PATH の `rufus` も見る (`-Command rufus`)。スタートメニューのショートカットも置く (`-Shortcut Rufus`) |
| `treesize` | TreeSize Free (ディスクのどこが場所を取っているかを見る) | `JAMSoftware.TreeSize.Free` | `windowsTreeSize` | inno の user スコープ (UAC は出ない。manifest の user と machine のインストーラーから winget が user を選ぶ。表の下の項)。有料版 (`JAMSoftware.TreeSize`) は入れない |
| `line` | LINE (デスクトップ版。Store の名前は LINE Desktop) | `XPFCC4CD725961` (Microsoft Store の source。`-Source msstore`) | `windowsLine` | exe のインストーラー (このユーザーに入る。UAC は出ない)。入れた後は LINE が自分で上がる ([後述](#line-microsoft-store-の-source)) |
| `op-cli` | 1Password CLI (`op`) | `AgileBits.1Password.CLI` | `onePassword` | zip の portable (このユーザーに入る。UAC は出ない) |

- 版は固定しない (`winget pin` も足さない)。アプリが自分で上がるか、`winget upgrade` で上げる。`skipped-versions.txt`・新しい版の知らせ
  (`pin-updates`) にも載せない ([PowerToys を入れる](#powertoys-を入れる-winget)と同じ形)
- 入っているかは `winget list --id <ID> --exact --source <source>` (source は既定で `winget`、LINE は `msstore`。winget が「アプリと機能」の一覧と MSIX を
  manifest と突き合わせる。winget 以外で入れたアプリも、突き合わせられれば数える) と、`-Command` を渡したときは PATH のそのコマンド (1Password CLI の `op`・Rufus の `rufus`。手で置いたものも数える) で見る。
  どちらかで見つかれば何もしない (上げも入れ直しもしない)
- winget が無い・`winget list` がほかの終了コードで落ちた (source を開けないなど) ときは、入っているか分からないので入れにいかない (終了コード 2)
- 入れるのは `winget install --id <ID> --exact --source <source>` (版・scope・インストーラーの種類は名指ししない)。`--silent` を付けないので、machine スコープの
  インストーラーは Windows のデスクトップに UAC の確認と進み具合の小さな窓を出す (per-machine の MSI は、管理者でない PowerShell から quiet で流すと
  UAC が出ずに落ちる。[Tailscale](#tailscale) と同じ)。SSH の会話では UAC を出せないので、デスクトップの端末で流す
- Voicemeeter Banana は仮想の音声の機器 (ドライバー) を入れるので、入れた後の runner の行に「再起動で効く」の ⚠ が出る。Windows の再起動は人がする
  (runner は再起動しない)
- 1Password CLI は zip の portable で、このユーザーの `%LOCALAPPDATA%\Microsoft\WinGet\Packages` に入る。`op` は新しく開いた端末から引ける (`WinGet\Links` の
  symlink か、置き場所を足したユーザーの PATH。[PATH の形](#path-の形))。昇格した PowerShell では winget 1.30 以降が portable を入れない
  ([昇格した PowerShell では入れない](#昇格した-powershell-では入れない)) ので、普通の PowerShell で流す。1Password のアプリと連携させるのは手作業
  (1Password の「設定」→「開発者」の「1Password CLI と連携」を on にする)
- Rufus は exe の portable (manifest の `InstallerType` が `portable` で `Scope` を書かない) で、1Password CLI と同じくこのユーザーに入り、`rufus` は新しく開いた端末から
  引ける (`WinGet\Links` の symlink か、置き場所を足したユーザーの PATH)。昇格した PowerShell では入れないので、普通の PowerShell で流す。入れるときに UAC は出ないが、
  Rufus は起こすたびに管理者を求めるので、そのたびに UAC の確認が出る。スタートメニューの検索に出すため、`-Shortcut Rufus` でショートカットも置く (次の項)
- winget の portable は exe を置いて PATH に足す (か `WinGet\Links` に symlink を作る) だけで、スタートメニューのショートカット (.lnk) を作らない。スタートメニューの
  検索は PATH を見ないので、そのままでは名前で引けない。`-Shortcut <名前>` (`-Command` と組で渡す) を渡したアプリは、このユーザーのスタートメニュー
  (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\<名前>.lnk`) にショートカットも置く。今は Rufus だけが渡す (portable の GUI アプリを足すときに渡す)
  - 指す先は winget の置き場所の exe そのもの (`%LOCALAPPDATA%\Microsoft\WinGet\Packages\<ID>_<source>\` の下の `<コマンド>.exe`。浅いものから探す)。置き場所の
    名前に版は入らず、`winget upgrade` でも同じ置き場所に入る (変わっても、下の `-Check` が指す先の違いを見て書き直す)。`WinGet\Links` の別名は指さない: 開発者モードでない Windows では
    winget が symlink を作れず、`Links` は空のまま置き場所をユーザーの PATH に足す (確かめた PC もこの形だった)。置き場所に無ければ、PATH (このプロセスの PATH と、
    ユーザー・PC 全体の PATH の今の値) で引いた `<コマンド>.exe` を指す (symlink ならその先)
  - 作業フォルダーは exe のフォルダー、アイコンは exe のもの (`IconLocation` に exe を書く)。このユーザーのフォルダーに置くので、UAC は出ない
  - 入っているかに加えて、ショートカットが無い・指す先が今の exe と違う (置き場所が変わった・手で別の所へ向けた) ときも `-Check` が終了コード 1 と
    「→ `Install-WingetApp -Id <ID> -Command <コマンド> -Shortcut <名前>` で揃える」を出し、runner の apply が引数なしで流して書き直す (入っているアプリにも
    `dotfiles apply --steps rufus` でショートカットだけ足せる)。exe が見つからなければ書かずに ※ の手順を出す
  - アプリを外しても (`winget uninstall`)、ショートカットは消さない (指す先の無いショートカットが残るので、手で消す)
- TreeSize Free の manifest は、同じ inno の exe を user スコープ (`/CurrentUser`) と machine スコープ (`/AllUsers`) のインストーラーとして持つ。winget は
  scope を名指ししなければ、設定 `installBehavior.preferences.scope` の既定 (`user`) で user を選び、setup は管理者でない入れ方でこのユーザーに入る
  (winget の設定を `machine` にした PC では `/AllUsers` を選び、UAC の確認が出る)。manifest の `ElevationRequirement` が `elevatesSelf` なので、winget は入れる前に
  「インストーラーは管理者として実行するように要求します。プロンプトが表示されます。」と出すが、user スコープの setup は昇格を求めない
- Visual Studio Code (`Microsoft.VisualStudioCode`) の本体導入・設定配布・拡張機能管理は runner の対象外とし、OpenTofu 専用モジュール `win/tofu/modules/vscode/` へ統合した ([OpenTofu](#opentofu))
- サインイン (Notion・Discord・Slack・LINE・Google Drive・Gemini) と、アプリの中の設定は手でする。Google Drive のアカウントと同期するフォルダー (ストリーミング・ミラーや、
  パソコンのフォルダーのバックアップ) も dotfiles では持たず、入れた後に Drive を開いて手で決める。Discord の「起動時に自動で開く」と「システムトレイに最小化」だけは、
  手順 `discord-settings` が off にする ([Discord の自動起動とトレイ](#discord-の自動起動とトレイ))
- 入れるのは Windows の runner。ホストの値 (dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml`) の `[tools]` で、アプリごとに
  on/off を書く:

  ```toml
  [tools]
  windowsDiscord = false   # all のホストで Discord は入れない
  windowsSlack = true      # minimum のホストで Slack を入れる
  ```

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps everything,7zip` | 入っていなければ入れる (machine スコープのものは UAC の確認が出る)。入っていれば何もしない |
| `Install-WingetApp -Id voidtools.Everything -Check` (PowerShell) | 入っているかを出すだけ (入っていれば終了コード 0、入っていなければ 3、確かめられなければ 2) |
| `Install-WingetApp -Id voidtools.Everything` (PowerShell) | 入っていなければ入れる (`-IfMissing` を付けても同じ) |
| `Install-WingetApp -Id AgileBits.1Password.CLI -Command op -Check` (PowerShell) | 1Password CLI を、PATH の `op` も見て確かめる |
| `Install-WingetApp -Id Rufus.Rufus -Command rufus -Shortcut Rufus` (PowerShell) | Rufus が入っていなければ入れ、スタートメニューのショートカットが無い・指す先が違えば作り直す |
| `Install-WingetApp -Id XPFCC4CD725961 -Source msstore -Check` (PowerShell) | LINE を、Microsoft Store の source (msstore) で確かめる (`-Check` を外すと、入っていなければ入れる) |

- `Install-WingetApp.ps1` は副作用の無い関数 (source ごとの winget の引数・受ける source の名前・`winget list` の終了コードの読み方・終了コード・状態の表・手で打つ形・ショートカットの状態と
  締めの行・exe の探し方 (一時ディレクトリに置き場所と PATH を作る)) と流れを
  `Install-WingetApp.Tests.ps1` で確かめる:

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/winget-app/Install-WingetApp.Tests.ps1
  ```

- runner の `runner/src/steps/ensure.rs` は、終了コードと、状態の表の見出し (`<名前> (winget の <ID>`) で分かれ、締めの行の手で打つ形
  (`Install-WingetApp -Id <ID>`・`-Source` を渡すときは `-Id` の直後に ` -Source <source>`・`-Command` を渡すときは ` -Command <コマンド>`・`-Shortcut` を渡すときは
  ` -Shortcut <名前>`) を直し方に出す。ショートカットを
  揃える締めの行 (「→ <手で打つ形> で揃える」) なら引数なしで流す。変えるときは向こうも直す (試験が ps1 の字と突き合わせる)。ショートカットを COM
  (`WScript.Shell`) で読み書きするところは、Windows で `-Check` と本番を打って確かめる

### Discord の自動起動とトレイ

Discord の設定 (System → General) の「起動時に自動で開く」(Automatically open Discord when your computer starts up) と「システムトレイに最小化」
(Minimize Discord to System Tray) は、どちらも既定で on。runner の手順 `discord-settings` (order 98。Discord を入れる手順 `discord` の後に流れ、道具の
switch も同じ `windowsDiscord`) が、どちらも off にする。置き場所は Discord 本体 (app-1.0.9271 の `resources\app.asar` と `discord_desktop_core` の
`core.asar`) を読んで確かめた。

| 設定 | 置き場所 | 手順がすること |
| --- | --- | --- |
| 起動時に自動で開く | このユーザーのレジストリ。`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` の値 `Discord` と、`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run` の値 `Discord` (タスク マネージャーのスタートアップ アプリの有効・無効) | どちらも消す (あるものだけ。Discord の画面でトグルを off にしたときと同じ)。Discord が動いていても消す |
| システムトレイに最小化 | `%APPDATA%\discord\settings.json` のキー `MINIMIZE_TO_TRAY` (無ければ on とみなされる) | `false` にする。ほかのキーと順は残し、Discord と同じ形 (2 字下げ・末尾の改行なし) で書く。無ければ (まだ一度も起動していない) そのキーだけで作る。書く前の中身は `%LOCALAPPDATA%\dotfiles\state\discord-settings\backup\` に写す (いちばん古いものと、新しい方から 10 個) |

- Discord が動いている間 (× で閉じてタスクトレイにいるときも) は settings.json を書かず、⚠ の行と `[段 2: 画面]` の ※ で知らせる。Discord は
  起動したときに settings.json を読み、終えるときに書き戻すが、読んだ後に外から書かれていると書き戻さなくなる (その後に画面で変えた値が保存されず、
  外から書いた値も次に起動するまで効かない) ため。タスクトレイの Discord のアイコンを右クリックして「Discord を終了」で終え、
  `dotfiles apply --steps discord-settings` を流し直す。動いているかは、この PC のどのセッションの Discord も数える (SSH の会話から流しても、
  デスクトップの Discord を見落とさない)。確かめられなければ書かない
- 入れたばかりの PC では、手順 `discord` が入れた Discord がそのまま起動していることがある。そのときは自動起動の値だけを消し、トレイは上のとおり
  Discord を終えてから流し直す
- Discord が自動起動の値を書くのは、入れたときと画面でトグルを on にしたときだけで、起動のたびには「値があれば書き直す」だけなので、一度消せば
  戻らない
- 「最小化して起動」(`START_MINIMIZED`) には触らない
- check と dry-run は読むだけ (レジストリも settings.json も書かない)。揃っていれば apply も何もしない
- 自動起動やトレイを使いたいホストは、ホストの値の `[tools]` に `windowsDiscord = false` を書いてから、Discord の画面でトグルを on に戻す
  (switch が on のままだと、次の apply でまた off にする。off にすると Discord を入れる手順 `discord` も流れなくなるが、入っている Discord は外さない)

| コマンド | すること |
| --- | --- |
| `dotfiles check --steps discord-settings` | 今の状態を出す (自動起動の値があるか・`MINIMIZE_TO_TRAY` の値。書くものがあれば、Discord が動いているか)。何も書かない |
| `dotfiles apply --steps discord-settings` | 自動起動の値を消し、Discord が動いていなければ `MINIMIZE_TO_TRAY` を `false` にする |

### LINE (Microsoft Store の source)

LINE のデスクトップ版は winget の source (winget-pkgs) に無く、Microsoft Store の source (`msstore`) にだけある (ID は `XPFCC4CD725961`。Store の
名前は「LINE Desktop」、公開元は「LINE (LY Corporation)」)。手順 `line` (道具の switch は `windowsLine`。all で on、minimum では off) は
`Install-WingetApp.ps1` に `-Source msstore` を渡し、`winget list` と `winget install` の `--source` を `msstore` にする。Store の manifest は
`https://storeedgefd.dsx.mp.microsoft.com/v9.0/packageManifests/XPFCC4CD725961?Market=JP` で読める (表は 2026-12-10 に読んだ形と、同じ日に
Windows 11 (winget v1.30.320) で入れて確かめたこと。決めたことは dotfiles-private の ADR 155 (`docs/adr/155_win_line_msstore_*`)):

| すること | 中身 |
| --- | --- |
| 同意 | msstore の source は、使う前に source の同意 (Terms of Transaction。この PC の地域の 2 文字を Store に送る) を、入れる前にパッケージの同意 (Microsoft Store のライセンス条項と LINE の利用規約) を求める。`Install-WingetApp.ps1` はどの source でも `winget list` に `--accept-source-agreements` を、`winget install` に `--accept-source-agreements` と `--accept-package-agreements` を渡すので、runner が流すとどちらにも同意して入れる (同意を聞く窓は出ない) |
| インストーラー | exe が 2 組ある。x64 は Microsoft の CDN に写した物 (`requestedExecutionLevel` が `asInvoker` の NSIS。manifest に `Scope` が無い)、x86 は LINE の CDN の `LineInst.exe` (manifest の `Scope` は `user`)。x64 の PC では winget が x64 の物を選ぶ。どちらもこのユーザーに入り、UAC の確認は出ない (x64 の物で確かめた) |
| 入れ方 | winget は manifest の Silent の switch (`/M`) を渡す (`SilentWithProgress` の switch が無いので、`--silent` を付けなくても同じ)。入れ終えても LINE は起動しない |
| 入る場所 | `%LOCALAPPDATA%\LINE` (`bin\<版>\`・`bin\LineLauncher.exe`・`bin\LineUnInst.exe`・`Data`)。「アプリと機能」の行は `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\LINE` (表示名 LINE・発行元 LY Corporation。`InstallLocation` は空) で、HKLM には無い |
| 上げ方 | LINE が自分で上がる (インストーラーに `LineUpdater.exe` がある)。Microsoft Store は exe のアプリを上げない。dotfiles も上げない (版は固定しない) |
| 版 | `winget show --id XPFCC4CD725961 --source msstore` の版 (Store の manifest の `PackageVersion`。2026-12-10 は 8.7.0.3303) は、入る LINE の版 (インストーラーの exe の版で、「アプリと機能」の `DisplayVersion` も同じ。2026-12-10 は 26.3.0.3916) と別の数。手順 `line` は版を見ないので、ずれても動きは変わらない |
| 入っているか | `winget list --id XPFCC4CD725961 --exact --source msstore`。winget が入れた LINE は、入れたときに winget が ARP (アプリと機能) の差分と manifest の `AppsAndFeaturesEntries` (ProductCode `line`・名前 LINE・発行元 LY Corporation) で突き合わせて残す記録で見つかる (入れた後の `Install-WingetApp -Id XPFCC4CD725961 -Source msstore -Check` が 0 になるのを確かめた) |

- winget 以外で入れた LINE (LINE の web から落としたインストーラー・Store のアプリから入れたもの) は、`winget list --source msstore` で見つからないことがある
  (Store の source の検索の答えに ProductCode が無く、`winget list` が「アプリと機能」の行と結べない見込み。確かめていない)。そのときは手順 `line` が「入っていない」とみて、
  1 度だけ msstore から入れ直す (入れ直しで動いている LINE が閉じることがある)。入れ直した後は、winget の記録で見つかる
- msstore の source が使えない PC (`winget source list` に `msstore` が無い・組織の方針で Microsoft Store の source を止めている) では、`winget list` が答えないので
  確かめられない扱い (終了コード 2) になり、入れにいかない (runner の行は「確かめられなかった」)。その PC はホストの値の `[tools]` に `windowsLine = false` を書く
- サインインと、LINE の中の設定は手でする (入れた後に LINE は起動しないので、自分で開いてからサインインする)

### winget のアプリを足す

1. `runner/src/steps/ensure.rs` の `SPECS` に `winget_app!` の行を足す (手順の名前・道具の switch・名前・winget の ID・UAC の確認が出るか・入れた後に
   再起動が要るか)。winget の manifest (`microsoft/winget-pkgs` の `manifests/<頭の字>/<発行元>/<名前>/<版>/<ID>.installer.yaml`) の `Scope` と
   `InstallerType` で、UAC の確認が出るかを決める。portable の GUI アプリ (スタートメニューに出したいもの) は、`winget_app!` でなく Rufus の行の形で書き、
   `params` に `("Command", "<exe の名前>")` と `("Shortcut", "<名前>")` を足して `command` にも ` -Command … -Shortcut …` を添え、`sync_notice` を書く
   (ショートカットを揃える流れで出す)。winget の source に無く Microsoft Store の source にだけあるアプリ (`winget search <名前> --source msstore` で ID を
   引く) は、`winget_app!` に `source: "msstore"` を足す (LINE の行。ps1 に `-Source msstore` を渡し、手で打つ形にも添える)。Store の manifest
   (`https://storeedgefd.dsx.mp.microsoft.com/v9.0/packageManifests/<ID>?Market=JP`) の `Scope`・`InstallerType` と、manifest が `Scope` を書かない
   インストーラーは落として中の manifest の `requestedExecutionLevel` で、UAC の確認が出るかを決める
2. `nix/lib/groups.nix` の `runnerOnlyTools` (`winTool` の行)・`shorts`・`runnerTools` に足す。
   dotfiles の root で `nix eval --raw ./nix#lib.windowsGroupsJson > win/runner/groups.json` と `nix eval --raw ./nix#lib.groupsDoc > nix/groups.md` で出し直す
3. 道具の数を数える試験 (`nix/tests/groups.nix` の runnerTools の数・`nix/tests/host-summary.nix` の「入る道具」の分母・runner の `host.rs` の
   `RUNNER_TOOLS`) と、`runner/src/steps/mod.rs` の並びの試験を直す
4. この節の表と、[runner の手順](#runner-の手順)・[ホストの値](#ホストの値)の表と一覧に足す

## winget の pin

winget で版を固定して入れるもの (OpenSSH・Google 日本語入力・ntn・Tailscale・ghq・fzf・starship・mise と、[bootstrap](#bootstrap-新しい-windows-で最初に流す) が
入れる 4 つ) は、入れた後に `winget pin add --id <ID> --exact` で pin (種類は Pinning) を足し、`winget upgrade --all` から外す。版を変えるときに
自分の pin に止められない打ち方は、winget の作り (`microsoft/winget-cli` の `WorkflowBase.cpp`・`PinningData.cpp`) に合わせて決めてある
([ADR 063](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/063_win_winget_pin_include_pinned_20261116T132001JST/README.md)):

| 打つもの | pin (Pinning) があるとき |
| --- | --- |
| 入っているものへの `winget upgrade --id <ID> --exact --version <版>` | 止められる (終了コード `0x8A150068`。版を名指しすると、名指しの upgrade でも pin を見る) |
| 上に `--include-pinned` を付ける | 通る (Pinning を越える。Blocking の pin と、Gating の pin の範囲の外は越えない) |
| 入っているものへの `winget install --version <版>` | 止められる (upgrade の道に移る。install は `--include-pinned` を受け付けない) |
| 入っていないものへの `winget install`・`winget uninstall`・`winget download` | pin を見ない (pin が残っていても) |

- 上げる道は `--include-pinned` を付けた upgrade (OpenSSH・Google 日本語入力・Tailscale と、bootstrap の `-Upgrade` の Git for Windows・GitHub CLI。
  bootstrap の `-Upgrade` は pin を外さない)、入れ替える道は uninstall → install (ntn・ghq・fzf・starship・mise。
  入っていない形にしてから入れるので pin を見ない)。どちらも `*.Tests.ps1` が確かめる (upgrade には `--include-pinned` を付け、install・
  uninstall には付けない)
- 手で揃えるときも、版を名指しした upgrade に `--include-pinned` を付ける (bootstrap の ※ の行と[版のずれを手で揃える](#版のずれを手で揃える))。
  pin は付いたまま残る
- `0x8A150068` で落ちたら (pin を Blocking・Gating に替えた・入っていると winget が見ているのに install を打った)、OpenSSH・Google 日本語入力・Tailscale は
  pin の確かめ方と外し方を ※ で添える。`winget pin remove --id <ID> --exact` で外して打ち直すと、揃えた後に pin を足し直す

## winget の新しい版を確かめる

winget で版を固定しているもの (OpenSSH・Google 日本語入力・ntn・Tailscale・ghq・fzf・starship・mise と、[bootstrap](#bootstrap-新しい-windows-で最初に流す) が
入れる Git for Windows・GitHub CLI・Visual Studio Build Tools・rustup) は、新しい版が出て 7 日たつと runner の `pin-updates` が
短く知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ)。上げるかはコーディングエージェントに聞かれて決める)。
手で詳しく見るときは、下の表の名前で `nix/scripts/check-winget-version.sh <名前>` を流す。

GitHub Actions の `winget-versions` ([`.github/workflows/winget-versions.yml`](../.github/workflows/winget-versions.yml)) は、固定した版や見送りの一覧を
変える PR で、書いた版が winget にあるかだけを確かめる (同じ script の `--pinned-only`。名前ごとに別の job)。新しい版があっても落ちず、定期には
流れない。Codex CLI と Claude Code は winget でなく GitHub の release から入れるので、ここでなく `codex-version`・`claude-code-version` が確かめる
([Codex CLI の新しい版が出たとき](#codex-cli-の新しい版が出たとき)・[Claude Code の新しい版が出たとき](#claude-code-の新しい版が出たとき))。

| 名前 | 固定した版と見送りの一覧 | 出た日 (猶予を数える起点) | 手順 |
| --- | --- | --- | --- |
| `openssh` | `pins.json` (`tools.openssh`)・`openssh/skipped-versions.txt` | GitHub の release (`PowerShell/Win32-OpenSSH`) が出た日 | [OpenSSH の新しい版が出たとき](#openssh-の新しい版が出たとき) |
| `google-japanese-input` | `pins.json` (`tools.google-japanese-input`)・`google-japanese-input/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release が無い) | [Google 日本語入力の新しい版が出たとき](#google-日本語入力の新しい版が出たとき) |
| `ntn` | `pins.json` (`tools.ntn`)・`ntn/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release が無い。配布物は ntn.dev) | [ntn の新しい版が出たとき](#ntn-の新しい版が出たとき) |
| `tailscale` | `pins.json` (`tools.tailscale`)・`tailscale/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release には winget に載らない版があるので比べない) | [Tailscale の新しい版が出たとき](#tailscale-の新しい版が出たとき) |
| `ghq` | `pins.json` (`tools.ghq`)・`ghq/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release の多くが winget に載らないので比べない) | [ghq・fzf の新しい版が出たとき](#ghqfzf-の新しい版が出たとき) |
| `fzf` | `pins.json` (`tools.fzf`)・`fzf/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release には winget に載らない版があるので比べない) | 同じ |
| `starship` | `pins.json` (`tools.starship`)・`starship/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release には winget に載らない版があるので比べない) | [starship の新しい版が出たとき](#starship-の新しい版が出たとき) |
| `mise` | `pins.json` (`tools.mise`)・`mise/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release には winget に載らない版と、数日遅れて載る版があるので比べない) | [mise の新しい版が出たとき](#mise-の新しい版が出たとき) |
| `agy` | `pins.json` (`tools.agy`)・`agy/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release が無い) | [Antigravity (agy) の新しい版が出たとき](#antigravity-agy-の新しい版が出たとき) |
| `thorium` | `pins.json` (`tools.thorium`)・`thorium/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release には winget に載らない版があるので比べない) | [Thorium Reader の新しい版が出たとき](#thorium-reader-の新しい版が出たとき) |
| `orca` | `pins.json` (`tools.orca`)・`orca/skipped-versions.txt` | winget-pkgs に載った日 (GitHub の release はほぼ毎日出て、winget に載らない版・遅れて載る版があるので比べない) | [Orca の新しい版が出たとき](#orca-の新しい版が出たとき) |
| `glab` | `pins.json` (`tools.glab`)・`glab/skipped-versions.txt` | winget-pkgs に載った日 (上流は GitLab.com で GitHub の release が無い) | [GitLab CLI (glab) の新しい版が出たとき](#gitlab-cli-glab-の新しい版が出たとき) |
| `aws-cli` | `pins.json` (`tools.aws-cli`)・`aws-cli/skipped-versions.txt` | winget-pkgs に載った日 (上流は安定版の GitHub release を出さない) | [AWS CLI の新しい版が出たとき](#aws-cli-の新しい版が出たとき) |
| `git` | `bootstrap/Install-Bootstrap.ps1` の `-GitVersion`・`bootstrap/skipped-versions/git.txt` | GitHub の release (`git-for-windows/git` の `v<X.Y.Z>.windows.<N>`。winget の版は N が 1 なら `X.Y.Z`、ほかは `X.Y.Z.N`) が出た日 | [bootstrap の固定した版の新しい版が出たとき](#bootstrap-の固定した版の新しい版が出たとき) |
| `gh` | `bootstrap/Install-Bootstrap.ps1` の `-GhVersion`・`bootstrap/skipped-versions/gh.txt` | GitHub の release (`cli/cli` の `vX.Y.Z`) が出た日 | 同じ |
| `pwsh` | `bootstrap/Install-Bootstrap.ps1` の `-PwshVersion`・`bootstrap/skipped-versions/pwsh.txt` | winget-pkgs に載った日 (7.6 の線の版だけを読む。7.7 は MSI が無く、MSIX は別の package。GitHub の release には読まない線の版も並ぶので比べない) | 同じ |
| `vs-buildtools` | `bootstrap/Install-Bootstrap.ps1` の `-VsBuildToolsVersion`・`bootstrap/skipped-versions/vs-buildtools.txt` | winget-pkgs に載った日 (GitHub の release が無い) | 同じ |
| `rustup` | `bootstrap/Install-Bootstrap.ps1` の `-RustupVersion`・`bootstrap/skipped-versions/rustup.txt` | winget-pkgs に載った日 (tag だけで GitHub の release を出さない) | 同じ |

- 確かめるのは `nix/scripts/check-winget-version.sh <名前>`。bootstrap 以外の 13 ツールは `win/pins.json` (`tools.<名前>.version`・`package_id`) から、bootstrap の 5 つは
  `win/bootstrap/Install-Bootstrap.ps1` の名前ごとの param (`-GitVersion` など) と ID の変数 (`$gitPackageId` など) から読み、
  winget-pkgs (`manifests/<頭文字>/<ID の . を / に>/<版>/`) と、出た日を引く先を GitHub の GraphQL API (`gh api graphql`) で読むので、
  Windows は要らない。手元で打つなら gh のログインが要る (GraphQL は匿名では打てない。CI は `GH_TOKEN`):

  ```sh
  nix/scripts/check-winget-version.sh openssh                 # 0 = 知らせることは無い、1 = 知らせることがある、2 = 確かめられなかった
  nix/scripts/check-winget-version.sh --pinned-only openssh   # 固定した版だけ (CI と同じ)。0 = winget にある、1 = 無い、2 = 確かめられなかった
  ```

  問い合わせは、版の一覧 (と release で数える名前の release の一覧) の 1 回と、winget-pkgs に載った日を引く版があれば版ごとの history
  (数本ずつに分けて並べて打つ。境目より後の commit だけをたどり、境目より前に足した版だけ全部をたどり直す。境目の日数と 1 回の本数は
  script の `history_days`・`history_chunk`)。どう読むかは script の頭の「GitHub の問い合わせ」、決めたわけは
  [ADR 159](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/159_pin_scripts_graphql_20261212T152213JST/README.md)

- 名前だけで流すと、新しい版は、出てから 30 日 (猶予) がたつまで ※ の行 (版・出た日・あと何日で知らせるか) に出すだけで、終了コードは 0 のまま
  - 追いついていない版がいくつかあるときは、いちばん早く出た版の日から数える。遅れ始めてから 30 日で知らせ、
    新しい版が続けて出ても先送りしない
  - 見送った版は数えない
  - 30 日は script の先頭の `grace_days` の 1 か所で決める (どの名前でも同じ)
- 猶予がたって知らせる (exit 1) のは:
  - 固定した版より新しい版が winget にある (見送りの一覧に無いもの) → 名前ごとの手順で、上げるか見送るかを決める。
    出た日が分からない (合う release や commit が無い) ときは、待たずに知らせる
  - GitHub に出た版が winget のこのパッケージに無い (OpenSSH・git・gh だけ。パッケージ ID が移ると、古い ID には
    新しい版が来ない) → 下の「パッケージ ID を確かめる」。runner の `pin-updates` にも依存の更新の skill の候補にも出ないので、依存の更新の
    ときに流して見る
- 猶予を置かずに知らせる (exit 1) のは、新しい版の知らせではなく、壊れていることの知らせ:
  - 固定した版が winget に無い (新しいマシンで入れられない) → winget にある版を選び直す。`--pinned-only` でも落ちる
  - パッケージが winget に無い (`Microsoft.OpenSSH.Beta` は 2025-04-09 に全部の版が外された)
    → 下の「パッケージ ID を確かめる」。`--pinned-only` でも落ちる
  - 版の形でないディレクトリがある・GitHub の最新の release から版が読めない・取った release に winget に載る側の
    ものが無い (版や名前の付け方、出し方が変わった) → script の読み方を直す
- パッケージ ID を確かめる: script が出す `winget search …` (`OpenSSH`・`JapaneseIME`・`ntn`・`Tailscale`・`ghq`・`fzf`・`starship`・`mise`・`AntigravityCLI`・`Thorium`・`Orca`・`GLab`・`Git.Git`・`GitHub.cli`・
  `BuildTools`・`Rustup`) で今のパッケージ ID を
  確かめる。移るなら `git grep <今の ID>` で出る所 (ps1 の `$packageId` と状態の表・bootstrap の見分け・テスト) と
  固定した版を直す
- 確かめられない (exit 2) のは、GitHub API の失敗・ps1 から版か ID が読めない・見送りの一覧の書き損じ。
  出た日を引く一覧 (GitHub の release・winget-pkgs の commit) だけが取れないときも、新しい版が猶予の中かを
  決められないので exit 2 になる (`--pinned-only` は出た日を引かない)。`!!` の行 (CI なら summary に出る) を見て、一時的な失敗なら流し直し、
  書き損じなら直す
- 見送るときは、その名前の `skipped-versions.txt` に「版 理由」を 1 行足して commit する。その版は runner の `pin-updates` も
  script も知らせなくなり、もっと新しい版が出ると、その版の猶予がたってからまた知らせる。固定した版以下になった行は消してよい (PR の job も
  「消してよい」と出す)。このファイルは manifest に無いので Windows へは配らない
- CI は、どれか 1 つを変えた PR でも全部の名前の job が走る。固定した版が今も winget にあるかを後から見直すなら、Actions の画面から手で流す

## 固定した版より新しい版の知らせ

Windows に固定した版で入れているものに新しい版が出て、出てから 7 日たつと、Windows の runner の手順 `pin-updates` (order 97) が、`dotfiles check`・
`dotfiles apply` の締めの表にその旨だけを短く出す ([runner の pin-updates](#runner-の-pin-updates))。上げるかは、コーディングエージェントに「dotfiles の Windows に固定した版を上げて」と頼んで決める。
依存の更新の skill がこの repo の拡張 (`.claude/skills/pjp-dotfiles-deps/`) を読み、猶予ごと (1 日・3 日・7 日) の上げ先の候補を
出して、上げるか (どの版か・上げないか) を聞き、選んだ版で PR を作る ([ADR 055](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/055_win_ntn_claude_code_pin_updates_20261114T185136JST/README.md)・[ADR 056](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/056_dep_update_repo_extension_20261115T100845JST/README.md))。

| 名前 | 固定した版 | 新しい版の一覧と出た日 | 見送りの一覧 |
| --- | --- | --- | --- |
| `openssh`・`google-japanese-input`・`ntn`・`tailscale`・`ghq`・`fzf`・`starship`・`mise`・`agy`・`thorium`・`orca`・`glab`・`aws-cli` | `win/pins.json` (`tools.<名前>`) | `nix/scripts/check-winget-version.sh --json` (winget-pkgs の版。出た日は [winget の新しい版を確かめる](#winget-の新しい版を確かめる) の表と同じ) | `win/<名前>/skipped-versions.txt` (「版 理由」) |
| `gcloud` | `win/pins.json` (`tools.gcloud`) | `nix/scripts/check-gcloud-version.sh --json` (GCS `cloud-sdk-release` の `windows-x86_64-bundled-python.zip`。出た日は `timeCreated`) | `win/gcloud/skipped-versions.txt` (「版 理由」) |
| `herdr-app`・`herdr-core` | `nix/pkgs/herdr-core/releases.json` | `nix/scripts/check-herdr-app-version.sh --json` (GitHub の tag のうち Windows の成果物があるもの。出た日は成果物の Last-Modified) | `nix/pkgs/herdr-core/skipped-versions.txt` (「app か core・版・理由」) |
| `codex` | `nix/pkgs/codex/releases.json` (Linux と macOS の `nix/pkgs/codex` も読む) | `nix/scripts/check-codex-version.sh --json` (GitHub の release (`openai/codex`) の tag `rust-v<X.Y.Z>`。新しく作った順に 100 件から。出た日は release が出た日) | `nix/pkgs/codex/skipped-versions.txt` (「版 理由」) |
| `claude-code` | `nix/pkgs/claude-code/releases.json` (Linux と macOS の `nix/pkgs/claude-code` も読む) | `nix/scripts/check-claude-code-version.sh --json` (GitHub の release (`anthropics/claude-code`) の tag `v<X.Y.Z>`。新しく作った順に 100 件から。出た日は release が出た日) | `nix/pkgs/claude-code/skipped-versions.txt` (「版 理由」) |
| `cua-driver` | `win/pins.json` (`tools.cua-driver`) | runner の `pin-updates` が GitHub の release (`trycua/cua`) の tag `cua-driver-rs-v<X.Y.Z>` (新しく作った順に 100 件から。出た日は release が出た日) を 7 日猶予で監視 | `win/cua-driver/skipped-versions.txt` (「版 理由」) |
| `git`・`gh`・`pwsh`・`vs-buildtools`・`rustup` | `win/bootstrap/Install-Bootstrap.ps1` の名前ごとの param (`-GitVersion` など) の既定値 | `nix/scripts/check-winget-version.sh --json` (出た日は [winget の新しい版を確かめる](#winget-の新しい版を確かめる) の表と同じ) | `win/bootstrap/skipped-versions/<名前>.txt` (「版 理由」) |

- 知らせるのは、固定した版より新しく、見送っていない版のうち、出てから 7 日以上たった版 (出た日は上の表。日数は出た時刻からの 24 時間の数で、
  依存の更新の skill の猶予 7 日の上げ先と同じ数え方)。7 日たっていない版と、出た日の分からない版 (GitHub の release で数える名前で、合う release が
  無い版など) は知らせない。知らせる版の数が 4 つ以上なら、頭と末尾と個数だけを出す
- herdr-app に知らせる版 (見送っていない、出てから 7 日以上たった新しい版) があるときは、続きの行の末尾に keys.json の注意 (※ と →) を添える。dotfiles がキーを
  書き足した keys.json には、herdr-app を上げても新しい既定のキーが足されない ([herdr-app のキー](#herdr-app-のキー))。上げる作業の中で、上げる版
  までの更新ノートの既定のキーを repo の `win/herdr-app/keys.json` に足す ([固定した版を上げる](#固定した版を上げる)の 3)。herdr-core だけのとき・
  herdr-app は見送った版か 7 日たっていない版だけのときは添えない
- 猶予ごとの上げ先の候補は、Linux の repo で次で出す (手で打ってよい。gh のログインが要る)。runner が知らせるのは 7 日たった版だけだが、頼んだ
  ときの候補は 1 日・3 日の猶予の版も出る (どれにするかは聞かれて決める):

  ```sh
  nix/scripts/windows-pin-updates.sh --candidates [--grace 1,3,7] [<名前>…]
  ```

  名前ごとに、新しい版 (出た日・何日前・URL、見送った版は理由)・猶予ごとの上げ先 (その日数以上たった、見送っていない新しい版の
  うち、いちばん新しいもの。出た日の分からない版は選ばない)・上げ方の節・見送りの一覧の場所を出す。依存の更新の skill は、同じものを
  JSON で読む (`--candidates --json`。固定した版だけなら、ネットワークを使わない `--list --json`。形は script の先頭)。どのマシンが入れるかによらず全部を出す。
  名前ごとの口 (`check-winget-version.sh --json --dates`・`check-herdr-app-version.sh --json`・`check-codex-version.sh --json`・`check-claude-code-version.sh --json`。どれも GitHub を GraphQL で読む) を並べて起こすので、
  全部の名前で数秒で返る (2026-12-12 に Linux で 7 秒ほど)
- 見送ると、今出ている新しい版は次から runner が知らせず、上げ先の候補にもならない (もっと新しい版が出たら、出てから 7 日たって、また
  知らせる)
- 対象の外: type-clipboard と op-reason (どちらも自作のアプリで、公開からの猶予を置かない。版は Release を出す流れで上げる。
  [後述](#type-clipboard-の新しい版を出したとき)・[後述](#op-reason-の新しい版を出したとき)) と PowerToys (版を固定しない)
- CI (`winget-versions`・`herdr-app-installers`・`codex-version`・`claude-code-version`・`gcloud-version`) は、新しい版を知らせない。固定した版や
  見送りの一覧を変える PR で、書いた版が公式と合うかだけを確かめる (名前ごとの script の `--pinned-only`。`herdr-app-installers` は、手順
  `hc-core-deny-ssh-start` の頼る hc の作りが変わっていないかも)。winget の名前と gcloud は、書いた版が取得元にあるかだけを見る (gcloud の sha256 は、
  書く人が zip から測った値のまま。合わなければ入れるときに止まる)。herdr-app・Codex CLI・Claude Code は sha256 (Claude Code は署名も) まで照らす。
  公開の後で差し替えられていないか・今も取得元にあるかを見直すなら、同じ script を手元で流すか、Actions の画面から手で流す

### runner の pin-updates

Windows の runner の手順 `pin-updates` (`runner/src/steps/pin_updates/`) は、`dotfiles check`・`dotfiles apply` が流す (`windowsGh` のホスト)。

```text
━━ [97] pin-updates: 固定した版より新しく、出てから 7 日以上たった版が出ていないかを知らせる ━━
!! Windows に固定した版より新しく、出てから 7 日以上たった版があります → コーディングエージェントに「dotfiles の Windows に固定した版を上げて」と頼み、上げるか (どの版か) を決める
   Windows の GitHub CLI: 2.103.3 → 2.104.0・2.105.0
…
  · [97] pin-updates          Windows に固定した版より新しく、出てから 7 日以上たった版があります → コーディングエージェントに「dotfiles の Windows に固定した版を上げて」と頼み、上げるか (どの版か) を決める
      ※ Windows の GitHub CLI: 2.103.3 → 2.104.0・2.105.0
```

- 名前の on/off は、Windows のホストの値の道具の switch (ntn は `windowsNtn`、Claude Code は `windowsClaudeCode`、
  herdr-app・herdr-core は `windowsHerdr`、Tailscale は `windowsTailscale`、Codex CLI は `windowsCodex`、Antigravity (agy) は `windowsAgy`、Thorium Reader は
  `windowsThorium`、Orca は `windowsOrca`、GitLab CLI (glab) は `windowsGlab`、AWS CLI は `windowsAwsCli`、Google Cloud CLI (gcloud) は `windowsGcloud`、Cua Driver は `windowsCuaDriver`。それを入れる手順と同じ switch) と、Windows の ghq の dotfiles の clone
  (`%USERPROFILE%\ghq\github.com\pollenjp\dotfiles\.git`。bootstrap の 5 つと、その clone の runner の手順 `ghq`・`fzf`・`starship`・`mise` が入れる ghq・fzf・starship・mise) で決める
- GitHub は Windows の gh (`gh api graphql`。bootstrap が入れてログインする) で読む。gh を起こすたびに Windows で数秒かかるので、全部の名前の
  winget-pkgs の版の一覧・出た日・tag を 1 回の問い合わせにまとめる (名前ごとに REST を打っていた前の形は、Windows の PC で 37 秒かかった)。
  winget-pkgs に載った日で数える名前は、7 日前の winget-pkgs の master の commit の木に版のディレクトリがあれば、載ってから 7 日以上たったとみる。
  GitHub の release で数える名前は、release の一覧 (新しく作った順に 30 件) から版に合う release の出た日を引く。Codex CLI と Claude Code は
  winget でなく、release の一覧 (新しく作った順に 100 件) の tag (`rust-v<X.Y.Z>`・`v<X.Y.Z>`) を版の一覧にし、`nix/pkgs/codex/releases.json`・
  `nix/pkgs/claude-code/releases.json` の固定した版と比べる (読み方は 2 つで共通。`runner/src/steps/pin_updates/release_pins.rs`)
- herdr-app・herdr-core の版ごとの Windows の成果物があるかと出た日 (Last-Modified) は、curl (PATH で最初に見つかるもの。ふつうは System32 の
  `curl.exe`。`Install-HerdrApp.ps1` も同じ探し方で同じ取得元を落とす) の HEAD で見る (runner に HTTP の crate を足さない)。(redirect の先の) 最後の
  応答が 404 の版は、Windows の成果物が無い版として数えない。ほかの状態・つながらない・Last-Modified が無いか読めない・curl が無いときは、出た日を
  確かめられないので ⚠
- 7 日は runner の定数 (`src/steps/pin_updates/mod.rs` の `GRACE_DAYS`。見出しと「無い」の行の字も同じ日数にする。試験が比べる)。決めたわけは
  [ADR 157](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/157_win_pin_updates_grace_20261211T161900JST/README.md)
- 締めの表の行: 見送っていない新しい版のうち、出てから 7 日以上たった版があれば `·` (知らせるだけで、終了コードに数えない。上げるのは repo の PR
  なので、`dotfiles apply` では直らない)。無ければ (7 日たっていない版だけでも) ✔。gh が無い・ログインしていない・確かめられなかった名前があれば ⚠
  (出力の `!!` の行がわけ)。何も書かず、check・dry-run・apply は同じ
- 見送りの一覧の空白は、C.UTF-8 の bash の `[[:space:]]` と同じに読む (全角の空白だけの行も読み飛ばす)
- SSH の会話 (鍵で入った会話) では、gh の資格情報 (Windows の資格情報マネージャー) を読めず、gh がログインしていないように見えるかもしれない
  (確かめていない)。そのときは ⚠ の行にその旨を添える。デスクトップの端末で流す
- `--candidates` と JSON の口は runner に写していない。依存の更新の skill は Linux の repo で `nix/scripts/windows-pin-updates.sh` の口を打つ

## PowerShell のテスト

`win/*/*.Tests.ps1` (`Install-OpenSSH.Tests.ps1`・`Install-HerdrApp.Tests.ps1`、winget の portable の道具の共通の枠の `WingetPortable.Tests.ps1` など) は、`*.ps1` の
副作用の無い関数を確かめる。
Linux の pwsh で流すので Windows には触らない。CI の `win-ps-tests` ([`.github/workflows/nix.yml`](../.github/workflows/nix.yml)) が、
flake が固定している nixpkgs の pwsh で全部を流す (`Start-PortForward.Tests.ps1` は PATH の ssh を引くので、nixpkgs の
openssh も渡す。`dotfiles.Tests.ps1` は PATH に ghq と fzf があれば cdrepo を本物でも流すので、nixpkgs の ghq と fzf も渡す。
`Invoke-DotfilesSelfUpdate.Tests.ps1` は PATH の git で一時の repo と手元の remote を作って `dotfiles --self-update` を流す。git の設定は一時の空のファイルに
し、git が無ければその試験を飛ばす。`Invoke-DotfilesRunner.Tests.ps1` は PATH の git で一時の repo を作って launcher を流し、python3 があれば手元の HTTP
server から runner の exe を落とす組も流す (無ければその組を飛ばす))。Windows に本当に入れる試験 (`link-picker/Test-InstallLinkPicker.ps1`) は
`*.Tests.ps1` と名前を分け、CI の `link-picker-msi` が GitHub の Windows の runner でだけ流す ([Install-LinkPicker.ps1 を書くときの注意](#install-linkpickerps1-を書くときの注意))。
手元で同じことをするには、repo の root で:

```sh
nix shell --inputs-from ./nix nixpkgs#powershell nixpkgs#openssh nixpkgs#ghq nixpkgs#fzf nixpkgs#python3 --command bash -c '
  rc=0; for t in win/*/*.Tests.ps1; do pwsh -NoProfile -NonInteractive -File "$t" || rc=1; done; exit "$rc"'
```

## Orca の keybindings.json

Orca が自分で書く形 (`JSON.stringify(…, null, 2)` + 改行。欄の並びも `version`・`keybindings`・`platforms`・`migrations`) に揃えてある。Orca が同じ内容を
書き直してもバイト列が変わらず、衝突にならない。

```sh
jq -b --indent 2 . win/orca/keybindings.json | cmp - win/orca/keybindings.json   # 何も出なければ揃っている (-b は Windows の jq にも LF で書かせる)
```

`null` はその操作の割り当てを外す。Ctrl+W をターミナルへ渡すため、`tab.close` と
`terminal.closePane` を外している。値の書き方は Orca の設定画面で変えたときと同じ。

- `tab.previousAllTypes`・`tab.nextAllTypes` は tab の移動を `Mod+ArrowUp`・`Mod+ArrowDown` (Windows では `Ctrl+↑↓`) と
  `Ctrl+Shift+Tab` (左へ)・`Ctrl+Tab` (右へ) にする。terminal のタブも内部ブラウザのタブも、並びの順に動く
- `tab.previousRecent` (最近使ったタブへの切り替え。Orca の既定は `Ctrl+Tab`) は外す。Orca 1.4.286 は `Ctrl+Tab` がこれに当たると、
  terminal でも内部ブラウザでも先にこちらを動かす (内部ブラウザでは Shift を見ずに照合するので `Ctrl+Shift+Tab` も取られる)
- terminal に focus があるときに `Ctrl+Tab`・`Ctrl+↑↓` が効くのは、Orca の設定の「Shortcuts in terminal」
  (`terminalShortcutPolicy`) が既定の「Orca first」のとき。「Terminal first」にすると、`tab.previousAllTypes`・`tab.nextAllTypes` は
  terminal では効かず、キーは端末へ渡る (2026-12-15 に Orca 1.4.286 のコードで確かめた)
- `worktree.navigateUp`・`worktree.navigateDown` は worktree (サイドバーの workspace の行) の移動を `Alt+ArrowUp`・`Alt+ArrowDown`
  (`Alt+↑↓`) にする (Orca の既定は `Mod+Shift+ArrowUp`・`Mod+Shift+ArrowDown`。Orca の既定のキーに `Alt+↑↓` を使うものは無い)。
  前は `Mod+Alt+ArrowUp`・`Mod+Alt+ArrowDown` (`Ctrl+Alt+↑↓`) にしていたが、Windows の Orca 1.4.286 ではそのキーで worktree が
  移らなかった。Orca 1.4.286 の renderer のキー処理は `e.getModifierState('AltGraph')` が true の keydown を何もせずに捨て、Windows は
  左の Ctrl と Alt を同時に押すと AltGr を押したとみなすので、Ctrl+Alt を含むキーは Orca に届かない (2026-12-12 に Orca のコードと
  Windows で確かめた)。Windows の Orca では Ctrl+Alt のキーを割り当てない
- `tab.openQuickCommandsMenu` (Quick Commands のメニューを開く。Orca の既定のキーは無い) を `Ctrl+Q` にする。下の
  「[Orca の Ctrl+Q で worktree を消す](#orca-の-ctrlq-で-worktree-を消す)」の入口。Windows の Orca は `Ctrl+Q` を何にも当てていない
  (メニューの Exit は win32 で accelerator が無く、既定のキーに `Mod+Q` は無い)。terminal に focus があっても「Shortcuts in terminal」が
  既定の「Orca first」なら Orca が取り、端末に XON は届かない。内部ブラウザに focus があっても開く。開くのは focus のある pane の tab bar の
  メニューで、Quick Commands が 1 つ以上あり、pane が repo の worktree のときだけ (2026-12-18 に Orca 1.4.288 のコードで確かめた)
- `platforms.win32` の `tab.openQuickCommandsMenu` (`["Mod+Q"]`。Windows では `Ctrl+Q`) と末尾の `migrations.legacySettings: "done"` は、
  Orca が設定画面でキーを割り当てたときに書いたものを取り込んだ。Orca は画面での割り当てを今の platform の欄 (`platforms.win32`) に
  書き、同じ書き込みで `migrations.legacySettings` を `done` にする。`platforms.win32` は共通の `keybindings` より先に効くので、
  Windows では `Ctrl+Q` が 2 か所にあっても同じ割り当てになる。起動のたびに走る古い設定の取り込みは `legacySettings` が `pending` の
  ときだけ書くので、この 2 つは apply のたびに書き直されない (2026-12-21 に Orca 1.4.288 のコードで確かめた)。画面でキーを変えると、
  同じように `platforms.win32` に書き足され、次の apply が衝突を出す (「[衝突したら](#衝突したら)」)
- `workspace.delete` (Delete Selected Workspace。既定 `Mod+Shift+Backspace`) は変えない。これが効くのはサイドバーの worktree の一覧の枠に
  focus があるときと、worktree の右クリックのメニューを開いている間だけで、消すのは一覧で選んだ worktree。terminal・内部ブラウザに
  focus があると効かない (2026-12-18 に Orca 1.4.288 のコードで確かめた)

`keybindings.json` を書き換えたら、Orca を起動し直すと効く (1.4.286 では、ファイルを書き換えただけでは効かなかった)。

### Orca の Ctrl+Q で worktree を消す

herdr-app の `Ctrl+Q` (mod pjp-worktree-remove) に近いことを、Orca の Quick Commands と `pjp child rm-worktree` でする。`Ctrl+Q` で
Quick Commands のメニューを開いて「この worktree を消す」を選ぶと、Orca がその worktree に新しい terminal のタブを作って
`pjp child rm-worktree` を打つ。

1. 消す worktree の表示名・path・branch と、止める端末 (作業中の agent も止まる) を出す
2. 未 commit の変更・git に無いファイルがあれば (消すと失われる)、並べて消さずに止まる。Orca の画面の Delete (中身を並べて確かめる
   小窓) で消すか、commit・stash してから打ち直す。どの remote にも無い commit は数を出すだけ (branch に残る)
3. `yes` と打って Enter のときだけ進む (`y` や Enter だけでは止める。押し違いの守り)
4. 同じ repo の main の worktree に pwsh の端末を作って見せ (`--focus`)、`orca worktree rm --worktree 'id:…' --delete-branch; if ($?) { exit }` を
   打たせる。Orca は worktree の端末と agent を止めてから worktree と branch を消し (merge 済みと確かめられない branch は残す。Orca の
   Delete と同じ)、成功したらその端末も閉じる。落ちたら、その端末に答えが残る

消す worktree の端末から `orca worktree rm` を打つと、Orca の CLI が `caller_terminal_in_target_workspace` で断る (消す前に worktree の
端末を全部止めるので、打った端末が答えを出せない)。そのため別の worktree (main の worktree) の端末で打たせる。repo の main の worktree・
folder の workspace・このマシンの外の host (SSH・WSL) の worktree は扱わない (Orca の画面で消す)。

Quick Commands への登録は、Orca の画面で 1 回する。runner はまだ配らない (置き場所は Orca の profile の settings の
`terminalQuickCommands` で、外から書く口は、Orca を閉じて SQLite を書く手か runtime の RPC しか無い):

1. Orca の Settings → Quick Commands で、コマンドを足す
2. 名前を「この worktree を消す」、command を `pjp child rm-worktree` (Enter を付ける)、範囲を全 project (global) にする

`pjp` は runner の手順 pjp-tools が `%LOCALAPPDATA%\dotfiles\bin\` に置く (Orca の端末の既定の shell が pwsh でも cmd でも同じに打てる)。
確かめるだけなら `pjp child rm-worktree --dry-run` (聞かずに、打つコマンドを出して終える)。

## PowerShell

配るのは共有設定の `powershell/dotfiles.ps1` だけで、`$PROFILE` そのものは配らない (`dotfiles --self-update` の中身の
`powershell/Invoke-DotfilesSelfUpdate.ps1` も配らず、`dotfiles` 関数が clone の中のものを呼ぶ。[clone を進める](#clone-を進める-dotfiles---self-update))。
`$PROFILE` はドキュメントの下にあり、ドキュメントの位置は OneDrive の設定でマシンごとに
変わる (この PC では `OneDrive\ドキュメント`) ので、manifest の `dst` に書けない。

`$PROFILE` に読み込みの 1 行を足すのは、runner の `powershell-profile` の手順 (`dotfiles.ps1` を配る手順の後に流れる。
[runner の手順](#runner-の手順))。
`pwsh.exe` に `$PROFILE` の場所を聞き、次の 1 行が無ければ足す:

```powershell
if (Test-Path "$HOME\.config\powershell\dotfiles.ps1") { . "$HOME\.config\powershell\dotfiles.ps1" }
```

- `Test-Path` で囲むのは、`$PROFILE` が OneDrive で他の PC へ同期されるため。dotfiles を
  配っていない PC でも、起動のたびにエラーを出さずに済む
- dot-source (`.`) で読む。`&` で呼ぶと子の scope で定義され、呼び終わりに消える
- 直して配ったら、開いている PowerShell では `. $PROFILE` で読み直す
- `$PROFILE` は手元のファイルのまま残る。dotfiles が足すのは、この 1 行と、その前に置く starship の init の 1 行 (runner の `starship-init`。
  [starship](#starship)) だけ。そのマシンだけの設定はそこに置いたままでよい。ただしキーの割り当て (`Set-PSReadLineKeyHandler`。PSFzf など) は、`dotfiles.ps1` を読む行より後に置く
  (`dotfiles.ps1` が EditMode を Vi に替え、PSReadLine は EditMode を替えるとそのモードの既定の割り当てに戻すので、前に置いた割り当ては消える。
  [Vi モード](#vi-モード))
- 足した 1 行を消すと、次からは足し直さない (Windows 側で外したものとして扱う)。戻すなら
  `dotfiles apply --steps powershell-profile --force`
- runner は `$PROFILE` の場所を pwsh に直に聞く。聞けないと足せないので、そのときは
  runner が出す次のコマンドを PowerShell 7 で 1 回打つ:

  ```powershell
  Add-Content -Path $PROFILE -Value 'if (Test-Path "$HOME\.config\powershell\dotfiles.ps1") { . "$HOME\.config\powershell\dotfiles.ps1" }'
  ```

alias の名前と中身は WSL の fish の abbr (`nix/home/modules/fish.nix`) と bash の alias
(`nix/home/modules/bash.nix`) とそろえてある。`dotfiles.ps1` は、同じ名前と中身を略語の表 (`$DotfilesAbbr`。
[略語を広げる](#略語を広げる-fish-の-abbr-に似せる)) にも持つ。
足す・直すときは 3 つを変える (`dotfiles.ps1` では function・alias と略語の表の両方。食い違いは `dotfiles.Tests.ps1` が見つける)。

| 名前 | 中身 |
| --- | --- |
| `e` | `exit` (シェルを抜ける。`exit` はキーワードなので function にしてある) |
| `c` | `agent-selector claude` (Claude Code。アカウントと option を矢印キーで選んで起こす。打ってすぐ Enter で `claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions`。runner の手順 `agent-selector` が置く exe。[agent-selector (c / cs / a / x)](#agent-selector-c--cs--a--x)) |
| `cs` | `agent-selector claude` (`c` と同じ) |
| `claude-selector` | `agent-selector claude` (`c` と同じ) |
| `a` | `agent-selector agy` (Antigravity CLI。打ってすぐ Enter で `agy-git --model gemini-4-neon-high --dangerously-skip-permissions`) |
| `agy-selector` | `agent-selector agy` (`a` と同じ) |
| `x` | `agent-selector codex` (Codex CLI。打ってすぐ Enter で `codex-git -c 'model_reasoning_effort="high"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon`) |
| `codex-selector` | `agent-selector codex` (`x` と同じ) |
| `gcl` | `git gh clone --recurse-submodules` (`git-via-gh.json` の `enable` が `true` のとき。`false`・未配置時は `git clone --recurse-submodules`) |
| `gf` | `git gh fetch --prune` (`enable` に応じて `git gh` / `git`) |
| `gfp` | `git gh fetch --prune && git gh pull` (`enable` に応じて `git gh` / `git`。Windows PowerShell 5.1 では `&&` の代わりに `; if ($?) { ... }`) |
| `gfp-base` | `git fetch --prune && git pull` (`enable` によらず素の `git` 固定。5.1 では `; if ($?) { ... }`) |
| `gfp-gh` | `git gh fetch --prune && git gh pull` (`enable` によらず `git gh` 固定。5.1 では `; if ($?) { ... }`) |
| `gpul` | `git gh pull` (`enable` に応じて `git gh` / `git`) |
| `gpull` | `git gh pull` (`gpul` と同じ) |

`c` が起こすのは Windows に入れた `claude.exe` (GitHub の release の zip から `%LOCALAPPDATA%\Programs\claude-code` に、
dotfiles が固定した版で入れる。[後述](#claude-code)) を叩き、WSL の claude とは別のもの (版は同じ)。

### 始まりの場所

`dotfiles.ps1` は、対話の PowerShell が System32 (`$env:SystemRoot\System32`。大文字小文字と末尾の `\` を問わない) で起動したら、`$HOME` へ移す。

- スタートメニュー・タスクバーの「PowerShell LTS」(MSIX の pwsh) から開くと、Windows が起こした pwsh を既定のターミナル (Windows Terminal) の
  タブに引き渡すだけなので、Windows Terminal の profile の `startingDirectory` ([Windows Terminal](#windows-terminal) の fragment) が効かず、
  作業ディレクトリが `C:\Windows\System32` のまま始まる。starship もそこを走査して「Scanning current directory timed out」を出す
- 移すのは対話の起動だけ。起動したときのコマンドラインの引数が、値を取らない次のスイッチだけ (引数なしも) のときに対話とみなす:
  `-NoLogo`・`-NoExit`・`-Login` (`-l`)・`-Interactive` (`-i`)・`-STA`・`-MTA`・`-NoProfileLoadTime` (`/NoLogo`・`--nologo` の形も)。
  `-Command`・`-c`・`-File`・`-f`・`-EncodedCommand`・script のパス・`-NonInteractive`・ほかの引数が 1 つでもあれば移さない。
  Claude Code・Codex の hook や道具・runner・CI は `pwsh -Command` / `-File` で `$PROFILE` を読み、作業ディレクトリに頼るため
  (`[Environment]::UserInteractive` は `pwsh -Command` でも True なので、判定に使わない)
- ほかに、host が `ConsoleHost` (VS Code の拡張の host などは除く)・標準入力を受けていない (`echo … | pwsh` ではない)・今の場所が
  FileSystem のときだけ。System32 の下 (`System32\drivers` など) は移さない
- `dotfiles.ps1` の頭で移す。`$PROFILE` でその前に読む starship の init は prompt の関数を置くだけで走査しないので、`$PROFILE` の行の並びは
  変えていない (走査は `$PROFILE` を読み終えた後の最初の prompt)
- Windows PowerShell 5.1 でも同じに動く。`-NoExit -Command …` のような開き方は移さない (知らない引数を含む)。そのときは `cd ~` で移る
- 試験は `win/powershell/dotfiles.Tests.ps1` の「始まりの場所」
### cdrepo (ghq の repo を選んで移る)

`cdrepo` は、ghq の repo の一覧 (`ghq list`) を fzf で絞り込んで 1 つ選び、`ghq root` の下のその repo へ移る。WSL の fish と bash の `cdrepo`
(`nix/home/modules/fish.nix`・`bash.nix` の function) と同じ動きにそろえてある (知らせる文と fzf の引数は `dotfiles.Tests.ps1` が突き合わせる)。
PowerShell 7 と Windows PowerShell 5.1 のどちらでも動く。

- fzf は `-1 +m` で起こす (候補が 1 つならそのまま選び、選べるのは 1 つ)。Enter で選ぶと移り、Esc・Ctrl+C で選ばずに抜けると移らない
  (そのときの `$LASTEXITCODE` は fzf の 130)
- ghq と fzf は、Windows の runner の手順 `ghq`・`fzf` (`dotfiles apply`) か `Install-Ghq`・`Install-Fzf` が winget で入れる ([ghq・fzf](#ghqfzf))。
  どちらかが無ければ、fish・bash と同じ `ghq is not installed`・`fzf is not installed` を出して止まる。PowerShell の function は終了ステータスを
  返せないので、止めたときは `$LASTEXITCODE` を 1 にする (fish・bash の `return 1` に当たる。`dotfiles` 関数と同じ)
- ghq の root は ghq の既定の `%USERPROFILE%\ghq` (bootstrap が dotfiles などを clone する所)。`ghq list` は `/` で区切って出すが、移った後の
  場所は `\` にそろう
- ghq と fzf (Go) は UTF-8 で読み書きするので、cdrepo は 2 つを呼ぶ間だけ `[Console]::OutputEncoding` と `$OutputEncoding` を BOM の無い UTF-8 に
  し、終わったら戻す。日本語の Windows の既定 (`[Console]::OutputEncoding` は CP932、5.1 の `$OutputEncoding` は ASCII) のままだと、ASCII でない
  repo のパスや ghq の root が化けて移れない。Windows PowerShell 5.1 は関数の中で替えた `$OutputEncoding` を外のコマンドへのパイプに使わないので、
  global の値を替えて戻す (5.1 と 7 で確かめた)
- ghq と fzf を入れた直後は、新しい PowerShell を開く。winget は置き場所をユーザーの PATH に足すだけなので、`dotfiles apply` を流した PowerShell
  のままでは `ghq is not installed` になる
- 略語ではない (fish でも function) ので、上の表と略語の表 (`$DotfilesAbbr`) には入れていない

### ssh の Host の補完

`ssh`・`scp`・`sftp` の後で Tab を押すと、ssh の設定 (`%USERPROFILE%\.ssh\config` と、そこから `Include` する `config.d\*.ssh_config`。
[ssh の設定](#ssh-の設定)) の `Host` の名前が候補に出る。PowerShell 本体にも Windows の OpenSSH にも Host の補完は無く、何もしないと
ファイルの名前の補完に落ちる。`dotfiles.ps1` が `Register-ArgumentCompleter -Native` で登録する (`ssh.exe` と打っても効く)。
PowerShell 7 と Windows PowerShell 5.1 のどちらでも動く。

| 打った行 (行末で Tab) | 候補 |
| --- | --- |
| `ssh pj` | `pjp-fox`・`pjp-lynx`・`pjp-otter` … (打ちかけの語で前方一致。大文字小文字は問わない) |
| `ssh me@pj` | `me@pjp-fox` … (`user@` を残す) |
| `ssh -p 22 pj`・`ssh -J pj` | `pjp-fox` … (値を取るオプションの後の宛先と、`-J` の踏み台) |
| `scp ./a.txt pj` | `pjp-fox:` … (`host:` の形。後ろに手元のファイルの補完も並ぶ) |
| `sftp pj` | `pjp-fox` … |
| `ssh -i k`・`ssh pjp-fox l`・`scp pjp-fox:/tmp/a` | 出さない (PowerShell のファイルの補完のまま) |

- 名前は `Host` の行から集める。1 行に並べた名前はみな出し、`*`・`?`・`!` を含む名前 (ワイルドカード・否定)・`-` で始まる名前・空白を含む
  名前は出さない。同じ名前は 1 つにし、大文字小文字だけ違う名前は別の名前として出す (ssh は Host の照合で大文字小文字を区別する。
  `ssh pjp-fox` は `Host Pjp-Fox` に当たらない)
- 打った字と大文字小文字まで合う名前を先に、その中は名前の順 (大文字小文字を問わない) に並べる (正しく打った `web` を、大文字小文字だけ
  違う `Web` に替えない)。引用符で始めた語 (`ssh 'pj`) も、引用符を外して絞る
- `Include` は ssh と同じ所を辿る。相対パスは入れ子の中でも `%USERPROFILE%\.ssh` から、`~` は `%USERPROFILE%`。ワイルドカードはどの段でも
  広げてパスの順に読み、glob と同じく名前の頭の `.` には当てない。`Match` の中の `Include` も辿る。入れ子は 16 段まで (ssh と同じ) で、
  輪になっても止まらない。ただし `%` の字 (`%d`・`%h` など) と `${…}` (環境変数) は広げない (その `Include` の先の Host は出ない。`%h` などは
  宛先で決まり、宛先を補完している間は決められない)
- 設定は Tab を押したときに読む。`$PROFILE` を読み込むときには読まないので、PowerShell の起動は遅くならない (`config.d` に足した Host も、
  開いている PowerShell ですぐ出る)。設定が無い・読めないときは何も出さず、ファイルの名前の補完に落ちる (誤りも出さない)
- 候補を出す所は、OpenSSH (10.6) の引数の読み方 (BSD の getopt。オプションは最初のオペランドか `--` で終わる) に合わせてある
  - `ssh`: 宛先 (オプションの後の最初の語) と `-J` の値。宛先より後ろ (遠くで動かすコマンド) には出さない。ssh は宛先の後ろにもオプションを
    書けるので、`ssh pjp-fox -J …` の `-J` の値にも出す
  - `scp`: どのオペランド (送り元・送り先) にも `host:` の形で出し、後ろに手元のファイルの補完を並べる (scp では `:` の無い名前は手元の
    ファイルになる)。`:`・`/`・`\` を含む語 (遠くのパス・手元のパス) には出さない。`-J` の値には名前だけ
  - `sftp`: 1 つ目のオペランド (宛先) と `-J` の値に、名前だけ (`sftp <Host>` で入れる)。2 つ目のオペランド (手元のファイル) には出さない
  - 値を取るオプションの値 (`-p 22`・`-i <鍵>`・`-F <設定>`・`-o <option>`・`-l <user>` など) には出さない。まとめたフラグ (`-vp 22`) と
    値をくっつけた形 (`-p22`) も読む。値を取るオプションはコマンドごとに違う (scp・sftp の port は `-P`、scp の `-p` は時刻を残すフラグ)
- 家は `%USERPROFILE%` (Windows の OpenSSH と同じ。Windows PowerShell 5.1 の `$HOME` は `HOMEDRIVE`・`HOMEPATH` から引くので、違うことがある)
- `-F <設定>` で別の設定を渡しても、補完は `%USERPROFILE%\.ssh\config` を読む。PC 全体の設定 (`%ProgramData%\ssh\ssh_config`) は読まない
- 行の分け方は `pf` の Host の一覧 (`Start-PortForward.ps1` の `Split-SshConfigLine`) と同じ。`pf` は PowerShell 7 だけで動き、
  `dotfiles.ps1` は 5.1 も読むので、`dotfiles.ps1` は写して持っている (直すときは両方を見る)。名前の選び方と `Include` の広げ方は補完の方が
  細かい (空白を含む名前・空の名前を出さない、同じ名前を大文字小文字を区別して 1 つにする、どの段のワイルドカードも広げる)
- 試験は `win/powershell/dotfiles.Tests.ps1` の「ssh の Host」「ssh の補完」「ssh の Tab」

### 略語を広げる (fish の abbr に似せる)

上の表の略語は、打った所 (入力行の中) で中身に広げてから実行する (WSL の fish の abbr と同じ)。`cs` と打って Space を押すと、
入力行が `agent-selector claude ` になる。何が動くかを打つ前に見られ、履歴にも広げた行が残る。`dotfiles.ps1` の略語の表 (`$DotfilesAbbr`)・
広げる所を決める関数 (`Get-DotfilesAbbrExpansion`)・PSReadLine のキーの割り当てでしていて、`$PROFILE` で読んだ対話の PowerShell で効く。
キーは [Vi モード](#vi-モード)の挿入モードに割り当てる。

| キー | すること |
| --- | --- |
| Space・`;`・`\|`・`&`・`)` | 略語を広げてから、打った字を入れる |
| Enter | 略語を広げてから実行する (行が閉じていなければ、いつもどおり次の行へ進む) |
| Ctrl+Space・Shift+Space | 広げずに空白を入れる (略語の名前のまま打ちたいときに使う。Ctrl+Space は fish と同じ。Shift+Space は Windows Terminal などで効き、herdr-app・hc の端末ではただの Space として届いて広がる) |

- 広げるのは、カーソルの直前で終わる語がコマンドの名前の位置にあり、表にあるときだけ。コマンドの位置かは PowerShell の構文で見る
  (入力行を Parser で読む)
  - 広げる: 行頭 (先頭の空白の後も)、`|`・`;`・`&&`・`||` の後、閉じていない `(`・`{`・`$(`・`@(` の中、`$x = hr` の右、2 行目、
    文字列の中の `$(` の中 (`"$(hr`。構文ではコマンドの位置)
  - 広げない: 引数 (`git hr`)・`-hr`、引用符の中、`& hr`・`. hr`、長い語 (`hrx`)、大文字小文字が違う語 (`HR`。表は区別する)、
    `$hr`、コメント、`--%` の後、function の名前・ハッシュテーブルのキー・リダイレクトの先、カーソルが語の後ろの空白の後や
    後ろの語の上にあるとき
  - `e` (中身の `exit` はキーワード) は、文の頭 (行頭・`;` の後・`$(`・`@(`・`{` の中・`$x = e` の右) でだけ広げる。`|`・`&&`・`||` の
    後と閉じていない `(` の中では、`exit` がコマンドの名前として読まれ、`exit` というコマンドは無いので落ちる (function の `e` なら
    シェルを抜ける)。そこでは広げずに function に任せる
- 広げた後に Ctrl+Z を 2 回押すと略語に戻る (1 回目で打った字を、2 回目で広げたのを戻す)。字を選んでいる間は広げない
- コマンドモードの Enter (`ViAcceptLine`) と、挿入モードの Ctrl+d (`ViAcceptLineOrExit`) で実行したときは広げない。略語の function・alias が
  そのまま動くので結果は同じで、履歴には略語のまま残る
- 略語の function・alias は残してある。script や PSReadLine の無い所 (`pwsh -File`・`-NonInteractive`・ISE) では今までどおり
  function・alias が動く (割り当ては PSReadLine を読み込んだ PowerShell でだけする)
- 広げた行は、function・alias を呼んだときと同じに動く。違うのはパイプの後に置いたときで、function (`hst` など) は前のコマンドの
  出力を中のコマンドへ渡さないが、広げた行 (`… | agent-selector claude`) は渡す (fish の abbr と同じ)
- 今の割り当ては `Get-PSReadLineKeyHandler | Where-Object Function -like 'DotfilesAbbr*'` で見られる
- Windows PowerShell 5.1 (PSReadLine 2.0.0) でも同じに動く (`&&`・`||` は 5.1 に無い)

fish の abbr との違い:

- 端末から貼り付けた文字でも広がる。端末の貼り付け (Windows Terminal の Ctrl+V・右クリックなど) は文字を 1 字ずつキーとして
  PSReadLine に送るので、貼り付けた行の中の略語も広がる (fish は bracketed paste の間は広げない)。PSReadLine の `Paste` (端末が
  Ctrl+V をそのまま PSReadLine に渡したとき。Vi モードの Shift+Insert は `Paste` ではない) は、まとめて入れるので広がらない
- `>` と `<` では広げない。PowerShell では `>` が前の語にくっつき (`Write-Output x> $null` は `x>` を出す)、広げると最後の語が
  変わる。`<` は PowerShell では使えない
- 広げずに空白を入れるキーは、fish の Ctrl+Space に Shift+Space を足した 2 つ。IME の切り替えに Ctrl+Space を割り当てた PC では、
  Ctrl+Space を IME が先に取って PowerShell に届かない (広げないキーが使えないだけで、害は無い) ので、Shift+Space を使う
  - Ctrl+Space は `Ctrl+Spacebar` と `Ctrl+@` の両方に割り当てている。herdr-app・hc の端末や WSL から開いた PowerShell のように、
    端末が Ctrl+Space を NUL の字で送ると PSReadLine には `Ctrl+@` として届く (Windows Terminal のように Windows のキーの形で送る
    端末では `Ctrl+Spacebar`)
  - Shift+Space は `Shift+Spacebar` に割り当てている。Windows Terminal などの Windows のキーの形で送る端末では Shift 付きの Space として
    届き、広げずに空白が入る。herdr-app・hc の端末は Shift+Space をただの空白の字で送るので、PSReadLine には Shift の無い Space として届き、
    Space と同じに広がる。herdr-app の中では Ctrl+Space を使う (IME が Ctrl+Space を取る PC の herdr-app では、広げずに空白を入れる
    キーが無い)

気をつけること:

- PSReadLine の Ctrl+Space の補完 (Vi モードの既定は候補を並べる `PossibleCompletions`。Windows モードの既定は補完メニューの `MenuComplete`) は
  使えなくなる (Tab の補完はそのまま)。Shift+Space には PSReadLine の既定の割り当てが無い (PSReadLine 2.4.5 で確かめた) ので、使えなくなるものは無い
- 割り当てが消える場合がある
  - `$PROFILE` で、`dotfiles.ps1` を読む行より後に `Set-PSReadLineOption -EditMode …` を打つと、割り当てが既定に戻る
    ([Windows モードに戻す](#windows-モードに戻す))
  - starship の `Enable-TransientPrompt` は Enter の割り当てを上書きする (Enter では広がらなくなる。Space などでは広がる)。
    今の `$PROFILE` では使っていない

### Vi モード

`dotfiles.ps1` は、入力行の編集を Vi の流儀にする (PSReadLine の EditMode を `Vi` にする。Windows の PowerShell の既定は `Windows`)。
`$PROFILE` で読んだ対話の PowerShell で効く。入力行は挿入モードで始まる。Esc でコマンドモード (Vim のノーマルモード) に入り、`h`・`l`・`w`・
`b`・`0`・`$` で動き、`x`・`dw`・`D` で消し、`i`・`a`・`I`・`A` などで挿入モードに戻る。コマンドモードの割り当ては PSReadLine の Vi の
既定のまま。挿入モードには、[略語を広げる](#略語を広げる-fish-の-abbr-に似せる)キーと、下の bash に似たキーを割り当てる。
`dotfiles.ps1` が割り当てるキーは、Windows PowerShell 5.1 (PSReadLine 2.0.0) でも同じに動く (Ctrl+u の関数の名前だけが違う。Vi モードの既定の
割り当ての違いは下の「Windows モードから替わるキー」)。

EditMode を替えると、PSReadLine はそのモードの既定の割り当てに戻す (同じモードを選び直しても戻す)。`$PROFILE` で `dotfiles.ps1` を読む行より
前に置いたキーの割り当て (`Set-PSReadLineKeyHandler`。PSFzf など) は消えるので、`dotfiles.ps1` を読む行より後に置く。

#### bash に似たキー

bash (readline) でよく使う行の中の移動と消し方を、挿入モードで bash と同じ動きにする。PSReadLine の Emacs モードと同じ関数に割り当てる。

| キー | PSReadLine の関数 | bash (readline) | Vi の挿入モードの既定 |
| --- | --- | --- | --- |
| Alt+f | `ForwardWord` (語の終わりへ) | `forward-word` | 無い |
| Alt+b | `BackwardWord` (語の頭へ) | `backward-word` | 無い |
| Ctrl+w | `UnixWordRubout` (前の空白まで消す) | `unix-word-rubout` | 無い |
| Alt+d | `KillWord` (語の終わりまで消す) | `kill-word` | 無い |
| Ctrl+a | `BeginningOfLine` (行の頭へ) | `beginning-of-line` | 無い |
| Ctrl+e | `EndOfLine` (行の終わりへ) | `end-of-line` | 無い |
| Ctrl+k | `KillLine` (カーソルから入力の終わりまで消す) | `kill-line` | 無い |
| Ctrl+u | `BackwardKillInput` (入力の頭からカーソルまで消す。PSReadLine 2.2.0 より前 (5.1 の 2.0.0) は同じ動きの `BackwardKillLine`) | `unix-line-discard` | `BackwardDeleteInput` (2.0.0 は `BackwardDeleteLine`。同じ所を消すが、消した字を Vi のレジスタに入れる) |

- `cd foo/bar baz` のような行では、止まる所は bash と同じ。行末から Alt+b で `baz` の頭、もう一度で `bar` の頭 (`/` で止まる)。
  Ctrl+w は空白だけを区切りにし、`cd foo/bar` の行末で押すと `foo/bar` を丸ごと消す
- 複数行の入力では、Ctrl+a・Ctrl+e はカーソルのある行の頭・終わりへ動き、もう一度押すと入力の頭・終わりへ動く。Ctrl+k・Ctrl+u は
  入力の終わり・頭まで消す (ほかの行も消える)
- Ctrl+k は、herdr-app・旧 herdr・tmux の中ではそれぞれの prefix に取られる。Ctrl+k を 2 回押すと PowerShell に届く
  (行の終わりまで消す。herdr-app は [herdr-app のキー](#herdr-app-のキー)の prefix → `Ctrl+K`)
- 消した字 (Ctrl+w・Alt+d・Ctrl+k・Ctrl+u) は、bash と同じく PSReadLine の kill ring に入る (続けて消すとつながる。クリップボードとは別)。
  ただし bash と違い、Vi モードには kill ring から貼るキー (bash の Ctrl+y の `yank`。PSReadLine の `Yank`) が無く、貼り戻せない
  (Ctrl+y は Vi の既定の `Redo` のまま)。コマンドモードの `p`・`P` が貼るのは Vi のレジスタ (コマンドモードの `x`・`dw`・`yw` などが
  入れた字) で、この 4 つで消した字ではない。消しすぎたら、挿入モードの Ctrl+z (`Undo`) かコマンドモードの `u` で戻す
- herdr-app の中の PowerShell では、Ctrl+←・Ctrl+→・Ctrl+Backspace にも Alt+b・Alt+f・Ctrl+w の割り当てが効く。herdr-app は既定の
  keys.json の `terminal` の節で Ctrl+← を `ESC b`、Ctrl+→ を `ESC f`、Ctrl+Backspace を `^W` として送り (readline では Alt+b・Alt+f・
  Ctrl+w に当たるバイト)、PowerShell にはそれが Alt+b・Alt+f・Ctrl+w として届く (`ESC` と字が一緒に届くので、Esc (コマンドモードに入る)
  にはならない)。この 3 つは herdr-app の既定のキーで、dotfiles の [`herdr-app/keys.json`](#herdr-app-のキー) は持っていない
  - Ctrl+→ は語の終わりへ移る。Windows のキーの形で送る端末 (Windows Terminal など) の Ctrl+←・Ctrl+→ は Vi の挿入モードの既定の
    `BackwardWord`・`NextWord` (次の語の頭へ) で、Ctrl+Backspace は `BackwardKillWord` (語の区切りの記号でも止まる)
- 語の区切りは空白と、PSReadLine の `WordDelimiters` の記号 (`/`・`-`・`.`・`;` など。字は `(Get-PSReadLineOption).WordDelimiters` で
  見られる。5.1 の PSReadLine 2.0.0 の既定には `!`・`?` が無い) で、英数字だけを語にする bash と違う。`_`・`$` などは語の中に入る
  (`echo $foo_bar` の行末から Alt+b で `$foo_bar` の頭へ。bash は `bar` の頭へ)。`WordDelimiters` はほかのキー (Ctrl+←→・
  Ctrl+Backspace・コマンドモードの `w`・`b` など) にも効くので替えない
- 今の割り当ては次で見られる (Windows PowerShell 5.1 の PSReadLine 2.0.0 の `Get-PSReadLineKeyHandler` には `-Chord` が無いので、
  `-Bound` から選ぶ。`-CIn` は大文字小文字を区別する。`Alt+F` は Alt+Shift+f で別のキー)。コマンドモードの割り当ては、キーが
  `<Ctrl+w>` のように `<>` で囲まれて出る

  ```powershell
  Get-PSReadLineKeyHandler -Bound | Where-Object Key -CIn 'Alt+f', 'Alt+b', 'Ctrl+w', 'Alt+d', 'Ctrl+a', 'Ctrl+e', 'Ctrl+k', 'Ctrl+u'
  ```

#### Windows モードから替わるキー

Vi モードにすると、挿入モードの次のキーが Windows モード (今までの既定) から替わる (主なもの。`dotfiles.ps1` が割り当てるキーは、上の表と
[略語を広げる](#略語を広げる-fish-の-abbr-に似せる)のとおり)。

| キー | Windows モード | Vi モード (挿入モード) |
| --- | --- | --- |
| Esc | `RevertLine` (入力行を消す) | `ViCommandMode` (コマンドモードに入る)。入力行を捨てるのは Ctrl+c (`CancelLine`) |
| Ctrl+a | `SelectAll` (全部を選ぶ) | `BeginningOfLine` (上の表) |
| Shift+←・Shift+→・Shift+Ctrl+←・Shift+Ctrl+→・Shift+Home・Shift+End | 字や語を選ぶ | 無い (挿入モードには字を選ぶ操作が無い) |
| Ctrl+c | `CopyOrCancelLine` (選んでいれば写し、いなければ入力行を捨てる) | `CancelLine` (入力行を捨てる) |
| Ctrl+x・Ctrl+Shift+c | `Cut`・`Copy` | 無い |
| Ctrl+v | `Paste` | `Paste` (同じ)。Shift+Insert の `Paste` は無い |
| Ctrl+d | 無い | `ViAcceptLineOrExit` (空の行では PowerShell を抜け、字があれば実行する) |
| Alt+. | `YankLastArg` (前の行の最後の引数を入れる) | 無い |
| Ctrl+h | `BackwardDeleteChar` | 無い |
| F8・Shift+F8 | `HistorySearchBackward`・`HistorySearchForward` (打った字で始まる履歴を探す) | 無い (↑・↓ の履歴はそのまま) |
| Ctrl+Enter・Ctrl+Shift+Enter | `InsertLineAbove`・`InsertLineBelow` | 無い |
| Tab・Shift+Tab | `TabCompleteNext`・`TabCompletePrevious` | `ViTabCompleteNext`・`ViTabCompletePrevious` (同じく候補を順に入れる) |
| Ctrl+Space | `MenuComplete` | `PossibleCompletions`。どちらも `dotfiles.ps1` の略語の割り当て (広げずに空白を入れる) が上書きする |
| Ctrl+r・Ctrl+s | `ReverseSearchHistory`・`ForwardSearchHistory` | 同じ。5.1 の PSReadLine 2.0.0 では別の関数 (`ViSearchHistoryBackward`・`SearchForward`) |

Ctrl+z (`Undo`)・Ctrl+y (`Redo`)・↑・↓ (履歴)・Home・End・Delete・Backspace は Windows モードと同じ。全部の割り当ては
`Get-PSReadLineKeyHandler` で見られる。

#### モードの印 (カーソルの形)

今のモードをカーソルの形で示す。挿入モードは縦棒、コマンドモードはブロック (どちらも点滅しない)。PSReadLine がモードを替えるたびに
`dotfiles.ps1` の handler (`Set-PSReadLineOption -ViModeIndicator Script -ViModeChangeHandler`) が呼ばれ、カーソルの形を替える列
(DECSCUSR。縦棒は `ESC [ 6 SP q`、ブロックは `ESC [ 2 SP q`。`Set-DotfilesViModeCursor` が書く) を端末へ書き、プロンプトを描き直す
(`InvokePrompt`)。`dotfiles.ps1` を読んだときにも縦棒にする (最初のプロンプトは挿入モードだが、PSReadLine はモードが替わるまで handler を
呼ばない)。

- 形が替わるのは、DECSCUSR を受ける端末。herdr-app・Windows Terminal と PowerShell の間の ConPTY は列を端末へ渡す (WSL から起こした
  PowerShell 7 と 5.1 の ConPTY で確かめた)
- starship のプロンプトは、描き直したときのモードで記号を替える (dotfiles の `starship.toml` は記号 (`character`) を替えていないので、starship の
  既定のまま挿入モードで `❯`、コマンドモードで `❮`)。
  形が替わらない端末でも、プロンプトの記号でモードが分かる。starship の init (`$PROFILE` で `dotfiles.ps1` より先に読む。runner の `starship-init` がその順に足す) もモードが替わるたびに
  描き直す handler を置くが、`dotfiles.ps1` はそれを包まずに置き換えて自分で描き直す (`. $PROFILE` で読み直しても、描き直しは 1 回)
- PSReadLine の `-ViModeIndicator Cursor` を使わないのは、5.1 の PSReadLine 2.0.0 の `Cursor` が Windows のコンソールの API でカーソルの
  大きさを替えるだけで列を書かず、ConPTY を通る端末では形が替わらないため (2.4.5 の `Cursor` は列も書くが、挿入モードは点滅する下線になる)
- 形を替えるのは handler と読んだときだけなので、プログラム (Vim など) がカーソルの形を替えて終わると、次のプロンプトはその形のままのことがある。
  Esc と `i` でモードを行き来すると直る。逆に、コマンドを流している間と、PowerShell を抜けた後も、カーソルは最後に書いた形 (多くは縦棒) の
  まま (端末の既定の形には戻さない)。戻すなら `[Console]::Write("$([char]27)[0 q")`
- プロンプトの色で示す形にも替えられる: `dotfiles.ps1` の handler の 2 つの命令を `Set-PSReadLineOption -ViModeIndicator Prompt` の 1 行に替える
  (コマンドモードの間、プロンプトを背景の色を替えて描き直す。starship の記号も替わる)。`dotfiles.Tests.ps1` のモードの印の試験
  (ViModeIndicator・handler・読んだときの縦棒) も直す。手元で試すだけなら、`$PROFILE` で `dotfiles.ps1` を読む行より後に同じ 1 行を置く
  (EditMode ではないので、割り当ては残る)

#### Windows モードに戻す

```powershell
# $PROFILE で、dotfiles.ps1 を読む行より後に置く
Set-PSReadLineOption -EditMode Windows
[Console]::Write("$([char]27)[0 q")   # dotfiles.ps1 が読んだときに縦棒にしたカーソルを、端末の既定の形に戻す
```

- EditMode を替えると、PSReadLine はそのモードの既定の割り当てに戻す。`dotfiles.ps1` の割り当て (略語を広げるキー・bash に似たキー) も
  無くなり、Windows モードの既定のキーになる (Ctrl+w は `BackwardKillWord`、Alt+f・Alt+b は割り当てが無いなど)。モードの印の handler は
  Vi モードでしか呼ばれない
- `dotfiles.ps1` を読む行より前に EditMode を替えても、`dotfiles.ps1` が Vi に替える
- 開いている PowerShell で試すだけなら、上の 2 行をそのまま打つ (`. $PROFILE` で Vi モードに戻る)

### dotfiles.ps1 を書くときの注意

- **BOM 付きの UTF-8 で保存する** (`.editorconfig` も `*.ps1` を `utf-8-bom` にしている)。
  Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読み、日本語コメントの次の行を
  黙って読み飛ばすことがある (`Set-Alias` の行が消えたのを確かめた)。PowerShell 7 はどちらでも読む

  ```sh
  head -c3 win/powershell/dotfiles.ps1 | od -An -tx1   # ef bb bf と出れば BOM 付き
  ```

- PowerShell の alias は引数を持てない。引数を足すものは function にする
- `exit` はコマンドではなくキーワードなので、`Set-Alias` で指せない (`Set-Alias e exit` だと
  `e` が「The term 'exit' is not recognized」で落ちる)。function の中に書く
- 既定の alias と同じ名前は `Set-Alias -Option AllScope -Force` で上書きする。alias は function
  より先に引かれるので、function を書いても既定の alias が当たる。5.1 の既定の alias には
  AllScope が付いていて、`-Option AllScope` が無いと上書きできない
- PSReadLine の命令 (`Set-PSReadLineKeyHandler` など) は `if (Get-Module -Name PSReadLine)` の中に書く。`dotfiles.ps1` は
  PSReadLine を読み込まない PowerShell (script・`dotfiles.Tests.ps1`・CI) でも読まれ、そこで打つと PSReadLine を読み込んでしまう
- キーの割り当ては `Set-PSReadLineOption -EditMode Vi` より後に書く (EditMode を替えると、PSReadLine はそのモードの既定の割り当てに戻す)。
  EditMode が Vi の間は、`-ViMode` を付けない `Set-PSReadLineKeyHandler` が挿入モードに割り当てる (コマンドモードに割り当てるなら
  `-ViMode Command`)
- 5.1 の PSReadLine 2.0.0 に無い関数・引数を使うなら、有るかを見て分ける (Ctrl+u の `BackwardKillInput` のように。`-Function` に無い名前を
  渡すと落ちる)。`dotfiles.Tests.ps1` は 5.1 でも流す (Windows で `powershell.exe -NoProfile -ExecutionPolicy Bypass -File …\dotfiles.Tests.ps1`)
- PowerShell 7 にしか無い書き方 (`??`・`?.`・三項演算子・`&&`・`||`・`-AsHashtable`・`Join-Path` の 3 つ目の引数) は使わない。`??`・`?.`・
  三項演算子・`&&`・`||` は 5.1 では構文の誤りになり、`dotfiles.ps1` のどこも動かなくなる。`-AsHashtable` と `Join-Path` の 3 つ目の引数は、
  5.1 ではその文が引数の誤りで落ちる (`dotfiles.Tests.ps1` が見る。CI の Linux の pwsh でも見つかる)
- `dotfiles` 関数の runner の流し方 (launcher を呼ぶ行と、launcher の無い clone の `cargo run …` の行) を直すときは、`Invoke-DotfilesSelfUpdate.ps1` の
  末尾の runner の行も同じに直す (`dotfiles --self-update` は進めた後に、その行で runner を流す。`Invoke-DotfilesSelfUpdate.Tests.ps1` が、同じものを
  同じ引数で打つかを突き合わせる)。launcher (`Invoke-DotfilesRunner.ps1`) も 5.1 で動かし、引数は `$args` で受ける (param ブロックを置くと、runner の
  `-h` などを PowerShell が自分の引数として読む。`Invoke-DotfilesRunner.Tests.ps1` が見る)。`Invoke-DotfilesSelfUpdate.ps1` も
  5.1 で動かす (同じ Tests が、7 にしか無い書き方を見る)
- 関数の引数をほかの script に渡すときは、配列を変数に入れてから `@変数` で広げる (`& $script @(…)` は配列を 1 つの引数で渡し、script の側で空白で
  つながった 1 つの字になる)

### Windows PowerShell 5.1 でも使うなら

5.1 は実行ポリシーの既定が Restricted で、`$PROFILE` を読まない。使うなら 5.1 で次の 2 つを打つ
(5.1 の実行ポリシーと `$PROFILE` は PowerShell 7 とは別):

```powershell
Set-ExecutionPolicy -Scope CurrentUser RemoteSigned
Add-Content -Path $PROFILE -Value 'if (Test-Path "$HOME\.config\powershell\dotfiles.ps1") { . "$HOME\.config\powershell\dotfiles.ps1" }'
```

## starship

Windows の starship (プロンプト) を、Linux と同じ形に揃える (dotfiles-private の `docs/superpowers/specs/2026-11-25-win-starship-install-design.md`)。
入れるものは 3 つで、どれも Linux の home-manager (`nix/home/modules/starship.nix`) が入れるものに当たる:

| もの | Windows で入れる手順 | Linux では |
| --- | --- | --- |
| starship 本体 (`starship.exe`) | runner の `starship` (`starship/Install-Starship.ps1`。order 97。[後述](#starship-を入れる-winget)) | `programs.starship.enable` が nixpkgs の starship を入れる |
| init の 1 行 | runner の `starship-init` (`$PROFILE`。order 94。[後述](#profile-の-init-の-1-行)) | home-manager が fish・bash の init を書く |
| 設定 `starship.toml` | manifest の `base = "nix"` の表 (手順 `files`。[後述](#starshiptoml)) | home-manager が同じ `nix/files/starship.toml` を `~/.config/starship.toml` に置く |

本体と init の 1 行は Windows にしか無い手順で、minimum の基本の道具 (Linux もどのグループでも入れる) なので道具の switch を
持たない (どのホストでもいつも on)。

### starship を入れる (winget)

`starship/Install-Starship.ps1` は starship を winget で入れ、版を `-Version` の既定値の 1 か所で固定する。版は Linux の home-manager が入れる starship
(`nix/flake.lock` の nixpkgs) と同じにする。[winget の portable の道具](#winget-の-portable-の道具) の共通の枠で揃え、形は [ghq・fzf](#ghqfzf) の fzf と同じ
(zip の中の portable。管理者は要らない。常駐も UAC も無いので、版のずれも揃える)。

| winget の ID | 固定した版 (`-Version` の既定値) | 置き場所 (`%LOCALAPPDATA%\Microsoft\WinGet\Packages\` の下) |
| --- | --- | --- |
| `Starship.Starship` | `1.28.1` | `Starship.Starship_Microsoft.Winget.Source_8wekyb3d8bbwe\starship.exe` |

| 打つもの | すること |
| --- | --- |
| `Install-Starship -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、差があれば 1、入っていなければ 3 (MSI の starship が入っている・昇格した PowerShell で winget を打てなければ 1) |
| `Install-Starship` (PowerShell) | 揃える (入れる・入れ替える (上げる・下げる)・pin を足す) |
| `dotfiles apply --steps starship` (PowerShell) | runner の手順で揃える (入っていなければ入れ、版か pin がずれていれば揃える。PATH のずれと MSI の starship は知らせるだけ) |
| `nix/scripts/check-winget-version.sh starship` (WSL・CI) | 固定した版を winget の版の一覧と比べ、新しい版があれば知らせる ([後述](#starship-の新しい版が出たとき))。GitHub Actions の `winget-versions` は、PR で固定した版が winget にあるかだけを確かめる (`--pinned-only`) |

揃えるときにすることは [ntn](#ntn) と同じ (取得を確かめてから外して入れ、pin を足し、読み直す)。違うところ:

- 入れる・取得を確かめるときは `--installer-type portable` で portable を名指しする。winget の `Starship.Starship` は portable の zip と
  machine スコープの MSI (`%ProgramFiles%\starship\bin`。UAC が要る) を並べ、名指ししないと winget は MSI を選ぶ
- MSI の starship (手で `winget install Starship.Starship` を打つと入る。x86 の MSI は `%ProgramFiles(x86)%\starship\bin`) が入っていると、portable と
  二重になり、winget の install と pin がどちらを指すかが決まらない (PATH ではマシンの MSI が先に引かれる)。そのため `Install-Starship` は何も入れずに
  止まり、`-Check` は 1 を返して外し方を出す (runner は知らせるだけ)。PowerShell で `winget uninstall --id Starship.Starship --exact --scope machine` を
  打って外し (UAC の確認が出る)、続けて `Install-Starship` か `dotfiles apply --steps starship` を打つ。外してから入れるまでの間に開いた PowerShell では、
  `Get-Command` で囲んでいない手書きの init の行がエラーを出すので、間を空けずに打つ
- 入れた後は、新しい PowerShell を開くと starship のプロンプトになる (winget がユーザーの PATH に足すのは、これから開く PowerShell の分。herdr-app の
  中の端末は herdr-app が起きたときの PATH を受け継ぐので、herdr-app を上げ直してから)
- 入れ替えるときに置き場所の starship.exe が動いている (描き終わらないプロンプトなど) と、置き換えられないので何も変えずに止まり、PID と
  コマンドラインを出す。終わらせてから打ち直す
- PATH で別の starship (scoop・`cargo install` のものなど) が先に引かれると、`-Check` の「PATH の starship」が ⚠ になる。揃える手順では直らないので、
  ※ の行の手順でその置き場所を外す
- 消すなら PowerShell で `winget pin remove --id Starship.Starship --exact` の後に `winget uninstall --id Starship.Starship --exact` を打つ (runner の手順は
  いつも on なので、次の `dotfiles apply` で入れ直す)

### $PROFILE の init の 1 行

runner の `starship-init` が、PowerShell 7 の `$PROFILE` (pwsh に聞く `CurrentUserCurrentHost`。[PowerShell](#powershell) と同じ) に次の 1 行を足す:

```powershell
if (Get-Command starship -CommandType Application -ErrorAction SilentlyContinue) { Invoke-Expression (&starship init powershell) }
```

- 置くのは `dotfiles.ps1` を読む行より前。starship の init は先に置かれた Vi モードの handler (`ViModeChangeHandler`) を包み、`dotfiles.ps1` は init の
  後に読まれる前提で、その handler を包まずに置き換える ([モードの印](#モードの印-カーソルの形))。逆の順だと、モードが替わるたびにプロンプトを 2 回描き直す
  - `dotfiles.ps1` を読む行があれば、そのすぐ前に差し込む。書き直す前の中身は `%LOCALAPPDATA%\dotfiles\state\starship-init\backup\` へ写す (10 回分)。
    書き直しは同じファイルへの上書き (OneDrive が同期するファイルを置き換えない)
  - 無ければ末尾に足す。新しい PC では、続く `powershell-profile` (order 95) がその後ろに `dotfiles.ps1` を読む行を足す
- `Get-Command` で囲むのは、starship の無い PC (入れる前・OneDrive の同期で `$PROFILE` だけが届いた PC) でも起動のたびにエラーを出さないため
  (`dotfiles.ps1` の行の `Test-Path` と同じ)。`-CommandType Application` は PATH の exe だけを引き、モジュールを探さない
- starship の init の行 (`starship` と `init powershell` を含む行。大文字小文字を問わず、頭に `#` を付けた行も) が既にあれば、足さずに記録だけする
  (手で書いた `Invoke-Expression (&starship init powershell)` と二重に init しない)。その行が `dotfiles.ps1` を読む行より後ろにあれば (どちらも頭に `#` の
  無い行のとき)、runner は動かさずに ⚠ で前へ移すよう知らせる
- 足した 1 行 (記録した手書きの行も) を消すと、次からは足し直さない (Windows 側で外したものとして扱う)。戻すなら `dotfiles apply --steps starship-init --force`。
  手書きの行を、`Get-Command` で囲んだこの 1 行に替えるときも、手書きの行を消してから同じく `--force` で流す
- 記録は PC ごと (`%LOCALAPPDATA%\dotfiles\state\starship-init.added.json`) なので、`$PROFILE` を OneDrive で同期している PC では、消した行を記録の
  無い別の PC の apply が足し直し、同期で戻ってくることがある。止めたいときは消さずに頭に `#` を付ける (`#` を付けた行は、どの PC でも足さない印になる)
- runner が見るのは `$PROFILE` (CurrentUserCurrentHost) だけ。starship の init を別のファイル (`$PROFILE.CurrentUserAllHosts` の `profile.ps1`・`$PROFILE` から
  読むファイル) に書いている PC では二重になるので、`$PROFILE` に頭に `#` を付けた `# starship init powershell` の 1 行を置く (足さなくなる)
- 差し込む所の前の行が行末の `` ` `` (次の行へ続く印) で終わるときと、`$PROFILE` が UTF-16 のときは書かずに、同じ 1 行を手で足す道を出す (UTF-16 でも、
  init の行があるかは読む)。pwsh が無いときも同じ

### starship.toml

starship の設定 `starship.toml` を、Linux と同じファイル (`nix/files/starship.toml`) から `%USERPROFILE%\.config\starship.toml` に配る。starship は環境変数
`STARSHIP_CONFIG` が無ければここを読む。配るのは manifest の `base = "nix"` の表 ([ファイルを足す](#ファイルを足す)) で、`dotfiles apply` の
手順 `files` が配る ([配る](#配る))。初めて配るときは、`dotfiles apply --dry-run` に
`[dry-run] コピー: …\.config\starship.toml`、`dotfiles check` に `無い (apply でコピーする): …\.config\starship.toml` と出る。

- starship はプロンプトのたびに設定を読むので、置いたら次のプロンプトから効く (読み直しは要らない)
- 置き先に手で書いた `starship.toml` があると、初めて配るときに「置いた記録が無く」の衝突になる ([衝突したら](#衝突したら))。Windows の中身を
  残すなら `nix/files/starship.toml` に取り込む (Linux の見た目も変わる)。`STARSHIP_CONFIG` で別のファイルを指している PC では、置いたファイルは読まれない
- 同じファイルを Linux (bash・fish) と Windows (PowerShell) の starship が読む。sh などの shell で判定・出力する custom module は `os = 'unix'` で
  Windows では出さない。Windows の starship は `shell` を PATH から引くので、sh を PATH に足した PC (Git for Windows の `usr\bin` など) ではプロンプトの
  たびに sh を起こし、bash は WSL の `bash.exe` (WindowsApps) に当たって WSL を起こす。`os = 'unix'` なら Windows では shell を探さずに飛ばし、Linux と
  macOS ではこれまでどおり判定する。runner の試験 (`runner/src/steps/files.rs` の `real_repo_starship_toml`) が、Unix の shell の custom module に
  `os` があるかを確かめる
- 今は custom module は無い (前は `custom.pjp_ssh_client` (ssh で入った shell と herdr の pane で、`PJP_SSH_CLIENT` が届いていないことを出す。
  Linux の herdr と ssh-agent の仕組み) があった。旧 herdr とともに、それを使う ssh の agent の固定名の仕組みをやめて外した)
- ほかの module は Windows でもそのまま使える (`sudo` は starship の既定の `allow_windows = false` で、Windows では出ない)。罫線 (`┌`・`│`・`└`) と
  絵文字 (`🕙`・`🌏`・`⚠`) は Linux と同じ字で、字体に無い字が □ で出るなら端末の字体を見る

### starship の新しい版が出たとき

固定した版より新しい版が winget に載って 7 日たつと、runner の `pin-updates` が知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。出た日は
winget-pkgs に載った日 (GitHub にも release を出すが、winget に載らない版 (1.10.0・1.20.0 など) があるので、GitHub とは比べない)。手で確かめる
script と見送りの一覧は [winget の新しい版を確かめる](#winget-の新しい版を確かめる)。

上げるとき:

1. 上げる版は、Linux の home-manager が入れる starship と同じにする (`nix/flake.lock` を上げて nixpkgs の starship が上がったら、Windows も同じ版に
   上げる。今の nixpkgs の版は `nix eval --raw --inputs-from ./nix nixpkgs#starship.version`)。その版が winget に載っていない・猶予の中なら、載るまで待つ
2. release notes で、PowerShell の init (`src/init/starship.ps1`。先に置かれた `ViModeChangeHandler` を包む形。`dotfiles.ps1` の Vi モードが前提にする) と、
   設定の読み方 (`nix/files/starship.toml` が警告なしで読めるか) に触る変更が無いかを見る。winget の manifest にまだ portable の zip があるか
   (`winget show --id Starship.Starship --version <版> --installer-type portable`) も見る
3. `win/pins.json` の `tools.starship.version` と、上の表の版を新しい版にし、`Install-Starship.Tests.ps1` を流して PR を出す (`winget-versions` が、
   書いた版が winget にあるかを確かめる)
4. merge したら、Windows で `dotfiles --self-update apply` (clone を進めてから流す。`--steps starship` で絞れる) を流す (runner が揃える)
5. `Install-Starship -Check` が「揃っている」になり、`starship --version` が新しい版を出すことを確かめる

見送るとき: `starship/skipped-versions.txt` に「版 理由」を 1 行足して commit する。版を戻すときは `-Version` を前の版にすれば、runner が下げる。

### Install-Starship.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 入口は道具の表 (`Get-StarshipTool`) だけを持ち、流れは共通の枠 ([WingetPortable.ps1 を書くときの注意](#wingetportableps1-を書くときの注意))
- 表の値 (版の拾い方・exe の置き場所・MSI) と、表を渡した流れは `starship/Install-Starship.Tests.ps1` で確かめる (Linux の pwsh):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/starship/Install-Starship.Tests.ps1
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`starship (winget の Starship.Starship`) と、締めの行の文言
  (`→ Install-Starship で入れる`・`→ Install-Starship で揃える`・`→ ※ の手順で直す`・`MSI の starship (machine スコープ) が入っている`・
  `昇格した PowerShell では winget が starship を入れない`) で分かれる。字は共通の枠が組む。変えるときは向こうも直す (runner の
  試験が入口と枠の字を突き合わせる)
- winget やプロセスに触る本物の部分は、実機で `-Check` と本番を打って確かめる

## herdr の TUI をやめた

Windows の herdr の TUI (winget の `Herdr.Herdr`。`herdr.exe`) は、前は dotfiles が固定した版で入れ、設定と PowerShell の `h*` を
配っていた。WSL・Linux の herdr (旧 herdr) をやめて `hr` (`herdr --remote`) でつなぐ先が無くなり、sidebar の印も置かれなくなったので、
Windows の分もやめた。代わりは [herdr-app](#herdr-app) と hc (herdr-core。[server 側の herdr-core (hc)](#server-側の-herdr-core-hc))。

| 外したもの | 前にしていたこと |
| --- | --- |
| `herdr/Install-Herdr.ps1`・`herdr/skipped-versions.txt`・`herdr/Install-Herdr.Tests.ps1` | winget の `Herdr.Herdr` を固定した版で入れ、pin を足す。見送った版の一覧とテスト |
| `herdr/config.toml` (→ `%APPDATA%\herdr\config.toml`) | herdr の TUI の設定 (キーバインド・sidebar) |
| WSL の `nix/scripts/bootstrap-windows-herdr.sh` と runner の手順 `herdr` | setup・`dotfiles apply` が入れ、ずれと前の `Herdr.Herdr.Preview` を知らせる |
| 新しい版の知らせの `herdr` (`check-winget-version.sh`・`bootstrap-windows-pin-updates.sh`・runner の `pin-updates`・CI の `winget-versions` の job) | 固定した版より新しい安定版を知らせる |
| PowerShell の `h`・`hss`・`hls`・`ha`・`hkill`・`hdel`・`hst`・`hreload`・`hsvstop`・`hr` (function・alias と略語) と `Install-Herdr` | herdr の CLI を短く打つ |
| `%USERPROFILE%\.ssh\config` の `Host *` の `SetEnv PJP_SSH_CLIENT=%u@%L` | ssh 先の旧 herdr に、この PC を名乗る ([ssh の設定](#ssh-の設定)) |

| 残したもの | わけ |
| --- | --- |
| herdr-app・herdr-core (hc)・herdr-app の mod・キー・skill | TUI の代わり。on/off のホストの値は今までどおり `windowsHerdr`。名前は前のまま |
| `%USERPROFILE%\.herdr\worktrees\` | herdr-app と hc の worktree の置き場所 ([herdr-app のキー](#herdr-app-のキー)) |
| sshd の `authorizedKeys` の iPhone・iPad の Herdr のアプリの鍵 | Windows の herdr-core につなぐ鍵で、TUI とは別のもの ([Herdr のアプリと hc からつなぐ](#herdr-のアプリと-hc-からつなぐ)) |

### 配ったファイルは残る

`herdr/config.toml` と `Install-Herdr.ps1` は manifest から外したが、runner は manifest から消したファイルを Windows 側から
消さない ([ファイルを足す](#ファイルを足す)の「manifest から消したファイル」)。`%APPDATA%\herdr\config.toml` と
`%USERPROFILE%\.config\powershell\Install-Herdr.ps1` は、下の手順で手で消す (`dotfiles check`・`apply` は何も出さない)。
残しても、読む `herdr.exe` と呼ぶ `Install-Herdr` が無くなるだけで害は無い。

`%USERPROFILE%\.ssh\config` は記録どおりなら、次の `dotfiles apply` が `SetEnv` の無い
中身に上書きする (手で直していれば衝突として止まる)。runner に記録が無い (前に WSL の setup が置いた) ときは
衝突になる。中身を見て `dotfiles apply --steps ssh-config --force` で上書きしてよい ([ssh の設定が衝突したら](#ssh-の設定が衝突したら))。

### Windows の PC から手で外す

runner は winget の package を外さない。入れていた PC では、herdr を使い終えてから PowerShell (昇格しない) で外す:

1. herdr の server を止め、`herdr --remote` の窓も閉じる (外の PowerShell で `herdr server stop`。`hsvstop` はもう無い)
2. pin と package を外す:

   ```powershell
   winget pin remove --id Herdr.Herdr --exact
   winget uninstall --id Herdr.Herdr --exact
   ```

3. ユーザーの PATH に `Herdr.Herdr` の置き場所 (`%LOCALAPPDATA%\Microsoft\WinGet\Packages\Herdr.Herdr_Microsoft.Winget.Source_8wekyb3d8bbwe`) の
   行が残っていれば外す (winget が足した行。`[Environment]::GetEnvironmentVariable('Path', 'User') -split ';'` で見る)。
   `%LOCALAPPDATA%\Microsoft\WinGet\Links\herdr.exe` が残っていれば消す
4. herdr の設定とセッションを消す: `%APPDATA%\herdr` (配った `config.toml` も) と `%LOCALAPPDATA%\herdr` (sidebar の幅などを覚えた
   `client-shell\`)。herdr-app と hc は別の場所 (`%LOCALAPPDATA%\Programs\herdr-app` など) なので、これらは消してよい。
   配った `%USERPROFILE%\.config\powershell\Install-Herdr.ps1` も消す
5. 前に `herdr update` を打っていた PC は、`%USERPROFILE%\.herdr\packages` と `%LOCALAPPDATA%\Programs\Herdr` と、その PATH の行も外す。
   `%USERPROFILE%\.herdr\worktrees\` は herdr-app と hc が使うので消さない
6. 前の `Herdr.Herdr.Preview` がまだ残っている PC は、`winget uninstall --product-code Herdr.Herdr.Preview_Microsoft.Winget.Source_8wekyb3d8bbwe`
   と `winget pin remove --id Herdr.Herdr.Preview --exact` で外す

- Linux の ssh 先に、前に `hr` が置いた `~/.local/bin/herdr` が残っていることがある ([`nix/README.md` の「旧 herdr をやめた」](../nix/README.md#旧-herdr-をやめた))

## herdr-app

herdr-app は herdr の desktop app (窓の中に、herdr-core (`hc`) の terminal と agent を並べる)。winget には無く、公式の入れ方は
PowerShell の `irm https://releases.herdr.dev/app/install.ps1 | iex` だけなので、`herdr-app/Install-HerdrApp.ps1` が公式の install.ps1
(app と、それが呼ぶ core の install.ps1) と同じ置き場所に、dotfiles が固定した版を入れる (遠くの script は流さない)。herdr-core も、
無ければ同じ script で入れる。どちらも、やめた winget の herdr の TUI (と WSL の herdr) とは別のもの
([ADR 048](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/048_win_herdr_app_official_layout_20261109T230034JST/README.md))。

app と core は自分で新しい版に上がる。上がる先を dotfiles が決めるため、取得元 (環境変数 `HERDR_RELEASES_URL`) を、固定した版だけを
載せた手元のフィードに向ける ([後述](#更新の取得元をフィードに替える))。

### herdr-app を入れる

| 打つもの | すること |
| --- | --- |
| `Install-HerdrApp -Check` (PowerShell) | 今の状態と固定どおりかを出すだけ。揃っていれば終了コード 0、揃っていないものがあれば 1、app が入っていなければ 3、確かめられない (引数や固定した版の書き方の誤り・思わぬ例外) なら 2 |
| `Install-HerdrApp` (PowerShell) | 揃える: フィードと環境変数を固定どおりに書き、公式から受け取った更新を消し、入っていなければ入れ、固定より古いか署名が合わなければ入れ直し (下げはしない)、足りない `Herdr.lnk`・PATH の行を足す (`-IfMissing` を付けても同じ) |
| `Install-HerdrApp -Uninstall` (PowerShell) | 外す ([後述](#herdr-app-を外す)) |
| `dotfiles apply` (runner の手順 `herdr-app`) | 揃っていなければ `-IfMissing` で揃え、揃いきらなければ (固定より新しい版が入っている・入れられない) ⚠ で知らせる |
| `nix/scripts/check-herdr-app-version.sh` (WSL・CI) | 固定した版の成果物 (core は Windows と Linux の 2 つ) が変わっていないかと、上げられる新しい版を確かめる ([後述](#固定した版を上げる))。`--pinned-only` なら成果物だけ (CI はこれを流す) |
| `nix/scripts/check-herdr-app-installers.sh` (WSL・CI) | 公式の install.ps1 が、写したときから変わっていないかを確かめる ([後述](#公式の-installps1-が変わったとき)) |

固定した版は `nix/pkgs/herdr-core/releases.json` (今は app 0.1.20・core 0.1.23) の 1 か所で決める。app の版と windows-x86_64 の sha256、
core の版・generation と linux-aarch64・linux-x86_64・windows-x86_64 の sha256 を持ち、Windows へは manifest が `herdr-releases.json` として
`Install-HerdrApp.ps1` の隣に配る。Linux のホストの herdr-core (home-manager) も同じ版で入る ([後述](#server-側の-herdr-core-hc))。公開から 7 日たった
版を、PR で上げる。

置くもの (app と core の置き場所は公式の install.ps1 と同じ。管理者は要らず、アプリと機能 (ARP) には載らない):

| 物 | 置き場所 |
| --- | --- |
| app | `%LOCALAPPDATA%\Programs\herdr-app` (`herdr-app.exe`・`herdr-app.svg`・`LICENSE`・`THIRD-PARTY-NOTICES`)。固定した版を公式の版つき URL (`releases.herdr.dev/app/<版>/herdr-app-windows-x86_64.tar.gz`) から落とし、dotfiles の sha256 と exe の署名を確かめて `System32\tar.exe` で展開する |
| スタートメニュー | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Herdr.lnk` (`herdr-app.exe` を指し、作業ディレクトリは `%USERPROFILE%`) |
| ユーザーの PATH | app と core の置き場所を末尾に足す (`HKCU\Environment` の生の値に足す。値の型と、ほかの行の `%VAR%` の書き方はそのまま) |
| core | `%LOCALAPPDATA%\Programs\herdr-core` (`herdr-core.exe`・`conpty\`・`THIRD-PARTY-NOTICES\`。`hc` が無ければ `hc.exe` を hard link で作る)。公式の置き場所にも PATH にも `herdr-core.exe` が無ければ固定した版を入れ、固定より古ければ公式と同じく `herdr-core.exe update --from` で差し替える (terminal は動いたまま。update は `%USERPROFILE%` で打つ。update が起こす新しい core は打ったフォルダを受け継ぐので、`dotfiles apply` を会話の worktree で打っても core をそこに置かない。[後述](#hc-の-core-の今のフォルダ)) |
| フィード | `%LOCALAPPDATA%\dotfiles\herdr-releases` (`app\latest.json`・`core\latest.json`・`core\<版>\manifest.json`)。固定した版だけを載せる ([後述](#更新の取得元をフィードに替える)) |
| 環境変数 | ユーザーの環境変数 `HERDR_RELEASES_URL` = フィードを指す `file:///…` の URL |

- 入れる前に、exe の Authenticode を `Get-AuthenticodeSignature` で見る。Valid で、発行先が全体で
  `CN=herdr, O=herdr, L=Wilmington, S=Delaware, C=US`、発行元が `CN=Microsoft ID Verified CS <3 字> CA <2 桁>, O=Microsoft Corporation, C=US`
  (Azure Artifact Signing の中間 CA。版によって `AOC CA 03`・`04`) でなければ入れない。証明書は版ごとに替わる (期間は 3 日) ので、指紋では
  なく発行先と発行元で照らす。`-Check` も、入っている exe の署名を見る
- 入っている exe の署名が合わなければ、版によらず固定した版を入れ直す (版は確かめていない exe が名乗るものなので)。合わない exe は動かさない
  (`--version` も打たない)。core は動いていれば止めてもらう (`server stop` も合わない exe なので打たず、タスク マネージャーなどで止める)
- 発行先が変わって入れられないと出たら (herdr の所在地が変わったなど)、herdr の告知で確かめてから `Install-HerdrApp.ps1` の
  `$HerdrAppPublisher` を書き換える PR を出す (CI は署名を見ないので、Windows で入れるときに初めて気付く)
- 入っている版が固定より新しいときは下げない (設定を古い版で読ませないため)。`-Check` が ⚠ で知らせるので、固定した版が追いつくのを
  待つか、`Install-HerdrApp -Uninstall` の後に入れ直す。取得元の変数を置く前に上がったか、変数が効いていない (公式から上がった) ときに起きる。
  署名は合うが版が読めない (`--version` の形が変わった・終わらない) ときも、新しい版かもしれないので入れ替えず ⚠ で知らせる
- `-Check` はネットワークを使わない。公式と違う置き場所 (winget など) の core は ⚠ にせず、※ で添えて触らない
- 入れられなかったら (ネットワーク・署名や sha256 が合わない・x64 でない PC)、⚠ で囲んで知らせ、そのまま次へ進む (runner は止めない)。
  core だけ入れられなかったときは、app は入れたまま終了コード 1 になる (次の `dotfiles apply` でもう一度入れにいく)
- 落とすのは公式と同じく `curl.exe` だが、つながらない (30 秒)・転送が止まった (60 秒のあいだ 1 KB/s を下回る) ときは打ち切る
  (公式は待ち続ける。runner が止まったままにならないよう)
- 新しく開くシェルから `herdr-app` と `hc` が引ける (`Install-HerdrApp` を打った PowerShell には、script が今のプロセスの PATH にも足す)
- 設定 (`~/.config/herdr-app`。テレメトリは既定で有効で、Settings → Privacy で変える) は dotfiles では配らない。自作の mod (`~/.config/herdr-app/mods/`
  の下) は runner の `herdr-app-mods` の手順が配り、`keys.json` には runner の `herdr-app-keys` の手順が dotfiles のキーだけを書き足す。ハブの
  mod `pjp-spaces` と、それを使う自分の layout `pjp-main` は runner の `herdr-app-pjp-spaces` の手順が置く
  ([herdr-app の mod](#herdr-app-の-mod)・[herdr-app のキー](#herdr-app-のキー)・[herdr-app の印 (pjp-spaces)](#herdr-app-の印-pjp-spaces))

### 更新の取得元をフィードに替える

release の app は、開いて 10 秒後と 1 時間ごとに取得元の `app/latest.json` を見て、新しい版を置き場所の隣に落とし
(`herdr-app.download` で展開して `herdr-app.new` と `herdr-app.new.json` にする)、再起動か終了のときにフォルダごと差し替える
(`herdr-app` → `herdr-app.old`、`herdr-app.new` → `herdr-app`)。止める設定は無い。app を上げた後の初回の起動で `hc update --version <版>` を
流し、core も上げる (core は動いているファイルを `<名前>.old-…` へ rename して差し替え、terminal は動いたまま)。

app も core (`hc update`) も、取得元の manifest にある sha256 しか確かめない (Windows では署名を見ない)。manifest と成果物は同じ
`releases.herdr.dev` にあるので、両方を差し替えられると防げず、汚染された版が 1 時間以内に入る。そこで:

- app と core は、取得元を環境変数 `HERDR_RELEASES_URL` から読む (無いときだけ `https://releases.herdr.dev`)。manifest は Windows の
  `curl.exe` で読むので、`file:///…` の URL なら手元のファイルを読める
- `Install-HerdrApp` が、固定した版だけを載せたフィードを書き、ユーザーの環境変数をそこへ向ける。フィードの成果物の URL は公式の版つき URL、
  sha256 は dotfiles の値。app と core はフィードに載った版にだけ上がり、sha256 が合わなければ断る (実機で確かめた)
- フィードに `install.ps1` は置かない。app の「core を入れ直す」(取得元の `core/install.ps1` を流す) は失敗し、core は dotfiles が入れる
- core の manifest (`core\latest.json`・`core\<版>\manifest.json`) には、Windows のほかに Linux (x86_64・aarch64) の target も載せる。herdr-app・hc が
  SSH の先の Linux の machine に core を入れるとき、同じ版のその target の build を取得元から落とすため ([後述](#server-側の-herdr-core-hc))
- 環境変数は、置いた後に開いた app と core からしか効かない。開いている app は、閉じて開き直す (置く前に開いた app は、公式から上がりうる)
- 置く前に開いた app が公式から落とした版を待たせていると (`herdr-app.new` と受け取りの `herdr-app.new.json`)、固定した版を入れた後でも、
  閉じるか開き直すときに差し替わる (app は、受け取りの版が動いている版より新しければ、変数も署名も見ずに差し替える)。`Install-HerdrApp`
  (runner) は、固定した版で署名の合うもの、のほかの受け取りを消し、`-Check` は「受け取った更新」の行の ⚠ で知らせる。消してから app を
  閉じて開き直す (消す前に閉じると差し替わる。開いたままだと、また公式から受け取りうる)
- ユーザーが自分で `HERDR_RELEASES_URL` を置いていても、揃えるときにフィードの URL に替える (前の値は状態の表に出る。`-Uninstall` では戻らない)
- `HERDR_RELEASES_URL` は、公式の install.ps1 が「(tests)」と書くテスト用の変数で、将来読まれなくなりうる。読まれなくなると app は公式の
  最新へ上がるので、次の `dotfiles check` (`-Check`) が「入っている版が固定より新しい」で知らせる。版を上げる前には、新しい版のソース
  (app は `src/update.rs`、core は `crates/herdr-core/src/releases.rs`) がこの変数を読むかを `nix/scripts/check-herdr-app-version.sh` で確かめる
- 7 日の猶予の分だけ、直りが届くのも遅れる。急ぎの修正は、ユーザーが決めて猶予を外して上げる

### server 側の herdr-core (hc)

herdr-app の machine (SSH でつなぐ先) は、その machine の herdr-core が terminal を持つ。手元の core が SSH で remote の `herdr-core connect` を
起動し、remote は非対話の sh で `herdr-core` を探す (PATH にあればそれ、無ければ `~/.local/bin/herdr-core`。Windows の remote は
`.\AppData\Local\Programs\herdr-core\herdr-core.exe`)。server になりうるホストには、herdr-core を同じ版で入れておく。

| ホスト | 入れるもの |
| --- | --- |
| Linux (dotfiles の home-manager) | `home/modules/herdr-core.nix` が、既定で全部の Linux のホストに `herdr-core`・`hc` を入れ、`~/.local/bin/herdr-core`・`hc` も同じ binary へのリンクにする ([`nix/README.md`「herdr-core (hc) を Nix で入れる」](../nix/README.md#herdr-core-hc-を-nix-で入れる)) |
| Windows | `Install-HerdrApp.ps1` が公式と同じ置き場所に入れる (remote が探す場所と同じ) |
| dotfiles を当てない Linux | herdr-app・hc が machine を足すときに `~/.local/bin/herdr-core` に入れる。取得元はフィードで、同じ版の Linux の build を固定した sha256 で確かめる |
| macOS | 対象外。フィードに macOS の target を載せていないので、Windows の herdr-app・hc から Mac に core を入れようとすると断られる (Mac には自分で入れる) |

- 版はどれも `nix/pkgs/herdr-core/releases.json` の core の版。同じ版なら、machine を足す・つなぐときに写し直しを聞かれない (古いと too old to talk to
  で写し直しを聞かれる)
- dotfiles が入れたホストへは `hc machine update` (と herdr-app の machine の更新) を打たない。Linux では `~/.local/bin/herdr-core` を落とした binary に
  置き換え (次の switch が、同じ版でもリンクに戻す)、Windows では固定した版より新しい版を入れうる。版は下の手順で、Windows と Linux を同じ PR で上げる
- Linux の store の core は、`hc update` が「nix のもの」として断る (`update it in your Nix configuration`)

### hc の core の今のフォルダ

hc の core (`herdr-core serve`) は、起こしたプロセスの今のフォルダを今のフォルダにして動き続ける。そこが worktree だと、Windows ではその worktree を消せず、
空のフォルダが残る (Windows はプロセスの今のフォルダを消させない)。upstream の herdr-core (0.1.23) の source で確かめた振る舞い:

- 起こし方: core が止まっているときに hc を打つと (`hc connect`・`hc get` など、core につなぐコマンドの多く)、その hc が core を起こし、core はその hc の
  今のフォルダを受け継ぐ (Windows の `spawn_detached` は `CreateProcessW` に `lpCurrentDirectory` を渡さない。Linux の systemd の起こし方も今のフォルダを
  渡す。Linux で `terminal.run` の既定の cwd が core を起こした所になる upstream の issue 470 も同じ根)。`hc update`・`herdr-core.exe update --from` も、
  古い core に `server.restart` を頼んだ後、打った hc が新しい core を起こす。Windows の core は起こした exe の名前で動く (`hc` が起こせば `hc serve`、
  `herdr-core.exe update` が起こせば `herdr-core serve`)
- 受け継ぐもの: core が起こす hold (`herdr-core hold`。端末の program を持つ) と machine のつなぎ (`wsl.exe`・`wslhost.exe`・`ssh.exe` の `herdr-core connect`)
  も、core の今のフォルダを受け継ぐ。小窓 `pjp-worktree-remove` は、これらが握る空のフォルダを「空のフォルダが残った」の警告にして控え、次に小窓を
  開いたときに消す ([herdr-app のキー](#herdr-app-のキー)の `d` の 2.)
- 起こし直しても消えない: `hc server restart` は、打った hc が古い core の終わりを待ってから新しい core を起こすので、新しい core はその hc の今のフォルダに
  なる (`%USERPROFILE%` の端末で打てば `%USERPROFILE%`)。古い core の machine のつなぎは古い core と一緒に終わり、新しい core が起こし直す。ただし
  hold は起こし直しても端末を持ったまま残り、同じ版の hold は新しい core でも新しい端末を受け続け (`hc server status --json` の `holders` の `current`)、
  端末が 0 でも core がいる間は終わらない。hold が終わるのは、新しい版の core に代わって新しい端末を受けなくなり (`hc update` の後) 持っている端末が
  全部終わったとき・`hc server stop`・サインアウトや再起動のとき。なので hold が握るフォルダは restart では消えない。フォルダは空で害は無いので、
  小窓の控えに任せる (`hc server stop` は全部の端末を終えるので、空のフォルダのためには打たない)。なお、restart の新しい core は先に起こした者のフォルダに
  なる: restart を打った hc より先にほかの hc (herdr-app のつなぎ・hook の `pjp` など) が core につなげばそのフォルダ、3 秒 (hold の
  `HC_HOLDER_GRACE_MS`) たっても core が戻らなければ hold が起こす (そのときは hold の今のフォルダ = 古い core のフォルダ)
- 防ぐ手 (dotfiles がしていること):
  - pjp の道具 (`pjp child`・`pjp mark`・`pjp hub`) は、hc と herdr-app の CLI をいつもホームで起こす (`nix/pkgs/pjp-tools/crates/pjp-core/src/herdr.rs` の
    `command`)。Claude Code の hook の `pjp mark hook` がハブの worktree で core を起こしても、core はホームに居つく。道具は、フォルダに頼る所で絶対パスの
    `--cwd` (か `git -C <絶対パス>`) を渡す (hc は `--on` も `--cwd` も無い `hc run`・`hc exec`・`hc file` に、自分の今のフォルダを既定の cwd として送る)
  - `Install-HerdrApp.ps1` は `herdr-core.exe update --from` を `%USERPROFILE%` で打つ (`dotfiles apply` を会話の worktree で打っても、update が起こす
    core をそこに置かない)
  - ログオンのときに core を起こす task ([次の節](#ログオンのときに-hc-の-core-を起こす)) は、作業フォルダを `%USERPROFILE%` にして起こす
  - `pjp hub hello` (Windows のハブ) は、core の今のフォルダが worktree の中 (`~/.herdr/worktrees/`・`~/.t3/worktrees/`・`~/orca/workspaces/` の下か、git の linked worktree)
    なら「hc の core」の行に !! を出す。今のフォルダは、`hc connect` で cwd を渡さずに API の `machine.exec` (`cmd.exe /d /u /c cd`) を頼んで読む
    (`machine.exec` は cwd を省くと core の今のフォルダで動く)。hold の今のフォルダは見えない
- 防げないもの: 会話 (Claude Code) が Bash で直に打つ `hc` と、人が端末で打つ `hc` は、その今のフォルダで core を起こす。core が止まっている間
  (起こし直し・更新の最中) に worktree で打つと、そこに居つく。気づいたら (hello の !!・小窓の警告)、上の「起こし直しても消えない」のとおり控えに任せる

### ログオンのときに hc の core を起こす

hc の core は、herdr-app を開くか hc を打つまで起きない。止まっている間、ほかのマシンの hc からはこの PC につなげないことがある
([Herdr のアプリと hc からつなぐ](#herdr-のアプリと-hc-からつなぐ))。つながる側にしておく PC では、ホストの値に書くと、runner の手順
`hc-core-at-logon` がタスク スケジューラに task を 1 つ置き、ログオンのたびに core を起こす。

```toml
[herdr]
coreAtLogon = true   # 書かなければ、どのグループでも false。[tools] windowsHerdr が on のホストでだけ書ける
```

| task の欄 | 値 | わけ |
| --- | --- | --- |
| 名前 | root のフォルダの `hc-core-at-logon-<ユーザーの SID>` | 同じ PC のほかのユーザーの task と重ならない |
| trigger | 今のユーザーのログオンだけ (繰り返さない) | 自分で `hc server stop` した core を、次のログオンまで起こし直さない |
| 権限 | 普段の権限 (Interactive・Limited) | 昇格した core は herdr-app から使えない |
| 動作 | `conhost.exe --headless "%LOCALAPPDATA%\Programs\herdr-core\herdr-core.exe" server start` | 窓を出さない。`hc server start` と同じもので、core がもう動いていれば、つなぐだけで終わる |
| 作業フォルダ | `%USERPROFILE%` | core は、起こした hc の今のフォルダに居つく ([前の節](#hc-の-core-の今のフォルダ)) |
| 優先度 | 4 | core と、端末の中のプログラムの全部が受け継ぐ。4 なら herdr-app から起こしたときと同じ。task の既定の 7 だと、全部が通常より低い優先度で動く |
| 上限 | 時間の上限なし・電池でも起こす | task の側から止めるきっかけを持たせない |
| 表示 | 隠しタスク | タスク スケジューラの画面では、「表示」→「隠しタスクを表示」で出る |

- `dotfiles apply` は task を置くだけで、core を起こさない・止めない。効くのは次のログオンから。今すぐ起こすなら、デスクトップの普段の (管理者でない)
  端末で `hc server start` を打つ。SSH の会話では打たない (hc が自分で断るのは、つなぎに来たときの暗黙の起動だけで、明示の `hc server start` は
  昇格した会話からも core を起こし、herdr-app がつなげなくなる)
- やめるとき: ホストの値から `coreAtLogon` を消して (か `false` にして) `dotfiles apply` を流す。前にこの手順が置いた task を消し、動いている core は
  止めない。タスク スケジューラで無効にしただけだと、次の apply が形の違いとして置き直す
- 自分が置いた task かは、task の説明に書いた印で見分ける。手で作った task は、同じ名前でも置き直さず、消さない
- task から起きた core は、task が終わった後も、task を止めた・消した後も動き続ける。環境変数は、herdr-app が起こしたときと同じく、ログオンした
  ユーザーとシステムのもの (hc 0.1.23 で確かめた)
- core が起きると、登録した machine (`hc machine ls`) へのつなぎと、`hc keep` の端末の立て直しも始まる (herdr-app を開いたときと同じ)
- 効かないとき: conhost は中の終了コードを伝えないので、task の「前回の実行結果」は、core を起こせなくても 0 になる。デスクトップの普段の端末で
  `hc server start` を打つと、わけが出る
- **ログオンより前に、SSH から昇格した core が起きていると、効かない。** SSH で入れる PC では、`denySshCoreStart` も一緒に書く
  ([次の節](#ssh-からは-hc-の-core-を起こせないようにする))
- OpenTofu の層には移せない ([`pilot_steps` で移管できる手順](#pilot_steps-で移管できる手順)に入れていない)。`main.tf` のあるホストでも、task を
  置く・消すのは runner だけ

### SSH からは hc の core を起こせないようにする

管理者のユーザーの SSH の会話は昇格していて、そこで起きた core には、herdr-app も普段の端末の hc もつなげない。hc は、このユーザーがデスクトップに
ログオンしている間は SSH の会話から core を起こさないが、だれもログオンしていない間 (PC を再起動した後・サインアウトした後) は起こす。ほかのマシンの
hc は、登録した machine に 30 秒までの間隔でつなぎ直し続けるので、[sshd](#sshd) と [Tailscale の無人運転](#tailscale-の無人運転) (既定で on) を使う PC
では、ログオンが遅れると昇格した core が先に起き、ログオンした後もつなげないままになる。ホストの値に書くと、runner の手順 `hc-core-deny-ssh-start`
が、SSH の会話からは core を起こせないようにする。

```toml
[herdr]
denySshCoreStart = true   # 書かなければ、どのグループでも false。[tools] windowsHerdr が on のホストでだけ書ける
```

- すること: hc の状態のフォルダ `%LOCALAPPDATA%\herdr-core\default` に、SSH で入った会話の印 NETWORK (S-1-5-2) からの書き込みを断る
  権限を 1 つ付ける。フォルダがまだ無ければ作る。次のコマンドと同じ:

  ```powershell
  icacls "$env:LOCALAPPDATA\herdr-core\default" /deny "*S-1-5-2:(OI)(CI)(WD,AD)"
  ```

- hc は core を起こすときに、このフォルダの錠のファイルを書き込みで開くので、起こすことだけが断られる (明示の `hc server start` も)。動いている core
  へのつなぎは pipe を通り、このフォルダに書かないので、SSH からの `hc run`・`hc exec`・Herdr のアプリは今までどおり使える。デスクトップの会話と、
  そこで動く task には NETWORK の印が付かないので、何も変わらない (hc 0.1.23 で確かめた)
- SSH の会話で `hc server restart` を打たない。動いている core は止まり、起こし直すところで断られる。端末があれば 3 秒ほどで core が自分で戻るが、
  無ければ、デスクトップで起こすまで止まったままになる (書いていない PC でも、ログオンしている間は hc 自身が断るので同じ)
- **失うもの: だれもログオンしていない間は、ほかの PC の hc と Herdr のアプリ (iPhone・iPad) からこの PC につながらない。** ただの ssh は使える。
  つなぐ側の `hc machine ls` には `cannot open core start lock: … (os error 5)` と出る。ログオンして core が起きれば、30 秒までの間隔のつなぎ
  直しでつながる。`coreAtLogon` も書いておくと、ログオンするだけで core が起きる
- ログオンの前にも hc を使いたいときは、つなぐ側で、別の session の machine を足す
  (`hc machine add <ssh の相手> --name <名前> --session <session の名前>`)。断るのは既定の session だけなので、そちらでは昇格した core が起き、
  デスクトップの core とは別に動く
- `dotfiles apply` は権限を付ける・外すだけで、core は起こさない・止めない。前から SSH の会話で起きた core が動いている間は、付けずに ⚠ で知らせる
  (付けると、その core が状態を書けず、`hc exec` が落ち、新しい端末を起こせなくなる)。デスクトップにログオンして、管理者の PowerShell で
  `hc server stop` を打ってから (その core の端末は終わる)、普段の端末で `hc server start` を打ち、もう一度 `dotfiles apply` を流す。デスクトップの
  管理者の PowerShell で起こした core は、普段の権限で流したときにだけ見分けられる
- やめるとき: ホストの値から `denySshCoreStart` を消して (か `false` にして) `dotfiles apply` を流す。外すのは、付けた記録
  (`%LOCALAPPDATA%\dotfiles\state\hc-core-deny-ssh-start.json`) があり、フォルダの NETWORK の行がこの手順の形だけのとき (同じ形を手で重ねていれば、
  一緒に外れる)。記録が無ければ、手で付けたものとみて触らず、外すコマンドを出す
- 触らずに ⚠ で知らせるもの: フォルダに NETWORK への別の権限がある (`icacls` で足し引きすると、その行も変わる)・フォルダか親がリンク・DACL が無い
  (拒否を足すとだれも入れなくなる)・環境変数 `XDG_STATE_HOME` がある (hc の状態のフォルダが別の場所になる)・錠のファイルに拒否が効いていない (親の
  権限を継がない設定か、明示の許可が先に効く。戻すコマンドを出す)
- フォルダを消して作り直したなどで外れていれば、次の `dotfiles apply` が付け直す。手で付けたほかの権限・継承の設定・所有者は変えない (親から継ぐ行は、
  権限を書くときに Windows が親に合わせ直す)
- SSH の会話から流した `dotfiles apply` でも付け外しできる (断るのは書き込みと追記だけで、権限を直すことは断らない)。hc の版を上げる回だけは、SSH の
  会話からは差し替えた後の core を起こし直せない。`Install-HerdrApp` は、そのわけで落ちて、差し替えが済んでいれば、知らせて進む
- hc の作りに頼っているので、版が上がって変わると、断らなくなる (付ける前の動きに戻る)。固定した版を変える PR の CI の job `deny-start` が、
  `win/herdr-app/Test-HerdrCoreDenyStart.ps1` で、上げる版でも作りのままかを見る。落ちたら、その版の hc が core を起こすときに開くものを source で
  見て、手順を合わせるまで上げない。手元の Windows でも流せる (専用の session と一時フォルダだけを使う):

  ```powershell
  pwsh -NoProfile -File win/herdr-app/Test-HerdrCoreDenyStart.ps1   # 0 = 作りのまま、1 = 変わった、2 = 確かめられなかった
  ```

### 固定した版を上げる

新しい版が公開から 7 日たつと、runner の `pin-updates` が知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。上げる版の中身は
`check-herdr-app-version.sh` で見る。固定した版より新しい版 (GitHub の tag で並べ、Windows の成果物が `releases.herdr.dev` にあるもの) のうち、公開
(成果物の Last-Modified) から 7 日たったものを知らせ、7 日の間の版は残りの日数を ※ の行に出す。新しい版の公開日を読めない (HEAD が 404 のほかで
失敗する・Last-Modified が無い) ときは、飛ばさずに「確かめられなかった」で終わる (404 の版は Windows の成果物が無い版として数えない)。

```sh
nix/scripts/check-herdr-app-version.sh                 # 0 = 知らせることは無い、1 = 知らせることがある、2 = 確かめられなかった (gh のログインが要る)
nix/scripts/check-herdr-app-version.sh --pinned-only   # 固定した版の成果物と manifest だけ (CI と同じ)。0 = 合う、1 = 合わない、2 = 確かめられなかった
```

GitHub Actions の `herdr-app-installers` ([`.github/workflows/herdr-app-installers.yml`](../.github/workflows/herdr-app-installers.yml)) は、固定した
版・見送りの一覧・`Install-HerdrApp.ps1`・公式の install.ps1 の記録を変える PR で流れる。`version` の job は `--pinned-only` で、書いた版の成果物と
manifest が合わなければ落ちる (新しい版があっても落ちない)。`deny-start` の job は、Windows で固定した版の core を動かし、手順
`hc-core-deny-ssh-start` の頼る作りが変わっていれば落ちる
([SSH からは hc の core を起こせないようにする](#ssh-からは-hc-の-core-を起こせないようにする))。

上げるとき:

1. `check-herdr-app-version.sh` の出力で、新しい版と sha256 (app なら core_min、core なら generation) と、その版のソースが `HERDR_RELEASES_URL` を
   読むかを見る。読まないと出たら上げない (取得元をフィードに替えられない)。script は文字があるかしか見ないので、出力の差分の URL で、取得元を
   決めるソース (app は `src/update.rs`、core は `crates/herdr-core/src/releases.rs`) の差分も読む (テストのときだけ読むように移っていないか)
2. CHANGELOG (`herdrdev/herdr-app`・`herdrdev/herdr-core` の `CHANGELOG.md`) で、設定・置き場所・更新の仕組みに触る変更が無いかを見る
3. app を上げるときは、既定のキーが増えた・変わったかも、上げる版までの app の CHANGELOG で見る。dotfiles がキーを書き足した keys.json には、
   herdr-app を上げても新しい既定のキーが足されない ([herdr-app のキー](#herdr-app-のキー))。app の CHANGELOG は、herdr-app の更新ノート
   (Settings → Updates の What's new) と同じ中身で、足すキーを「if you edited keys.json, add …」のように keys.json に触れて書く
   (runner の新しい版の知らせも、app に新しい版があればこの注意を添える)
   - Windows か Linux で効くキー (macOS だけの `cmd-` のキーは除く) を、repo の `win/herdr-app/keys.json` の同じ section に足す。
     merge の後、Windows の runner の `herdr-app-keys` が各 PC の keys.json に書き足す (Linux の `dotfiles.herdrApp.mods.enable` のホストは setup の
     手順 `bootstrap-herdr-app` が同じ keys.json を書き足すので、片方の OS だけの項は、もう片方で困らないかも見る。新しい PC は、herdr-app が
     新しい版の既定で keys.json を書くので、そのままでも入る。足すのは、keys.json を書き足し済みの PC のため)
   - 増えた・変わった既定のキーが、dotfiles のキー (`win/herdr-app/keys.json`) と同じ section の同じキーなら、keys.json には足さず (dotfiles の
     値のまま)、その既定の値を `win/herdr-app/keys.defaults.json` に書く (今ある行なら新しい既定の値に替える)。書かないと、新しい PC で runner が
     そのキーを衝突として ⚠ で残す。細かい section (`terminal` など) に dotfiles のキーと同じキーが増えたときは、端末に focus がある間は
     dotfiles のキーが効かなくなるので、PR の本文に書いて扱いを決める
   - 足さないと決めたキーと、Windows か Linux で効くキーが無かったことは、PR の本文に書く
4. 公式の install.ps1 が、写したときから変わっていないかを `nix/scripts/check-herdr-app-installers.sh` で見る。変わっていたら、同じ PR で
   [公式の install.ps1 が変わったとき](#公式の-installps1-が変わったとき)の手順で合わせる (PR の `installers` の job も同じものを比べるので、
   合わせないと落ちる)
5. `nix/pkgs/herdr-core/releases.json` の版と sha256 (app も core も linux-aarch64・linux-x86_64・windows-x86_64 の 3 つ。core は
   generation も。app の Linux の 2 つは Linux の herdr-app (`nix/pkgs/herdr-app`) が読む) と、「[herdr-app を入れる](#herdr-app-を入れる)」の「今は」を新しい版にする。Windows と Linux は、この 1 つの PR で一緒に上がる。
   core は app の core_min 以上にする。core の generation が固定と違うと出たら、app を、その generation の core と話せる版と一緒に上げる
   (`update --from` は generation を見ないので、core だけを上げると app と話せない core が入る)。`Install-HerdrApp.Tests.ps1` と
   `nix build ./nix#checks.x86_64-linux.herdr-core-test ./nix#checks.x86_64-linux.herdr-core-git-via-gh-test ./nix#checks.x86_64-linux.herdr-app-test`
   (Linux の build と `hc --version`・`herdr-app --version`。
   gitViaGh の包みのほうは、hc が login の環境を取り込むときの名前 `HC_LOGIN_CAPTURE` が本物の binary にあるかも見る。
   [`nix/README.md`「hc の core の env と hc の子の PATH」](../nix/README.md#hc-の-core-の-env-と-hc-の子の-path)) を流して PR を出す (CI の `version` の
   job が、書いた版の成果物と manifest が合うかを target ごとに確かめる)
6. merge したら、Windows で `dotfiles --self-update apply` を流す。フィードが新しい版に書き換わり、`-IfMissing` が app と core を上げる (署名と
   sha256 を確かめてから。動いている app は置き場所の rename で入れ替わり、再起動で新しい版になる)。開いている app も、1 時間以内にフィードの版へ
   上がる。Linux のホストでは、`~/dotfiles/setup --self-update --update` (home-manager の switch) が新しい版の herdr-core を入れる (動いている core は、次に起動したときから新しい版)。
   machine としてつなぐホストは続けて上げる (版が混ざると、つなぐときに写し直しを聞かれる)。3 で keys.json に足したキーは、
   同じ `dotfiles apply` の手順 `herdr-app-keys` が書き足す ([herdr-app のキー](#herdr-app-のキー))
7. `-Check` が「揃っている」になり、app が起動することを確かめる。ハブのホスト (`herdrHub`) では、app を開き直した後にもう一度 `dotfiles apply`
   (`--steps herdr-app-pjp-spaces` で絞れる) を流す。新しい版が開くときに書き戻す同梱の main に合わせて、pjp-main を作り直す
   ([herdr-app の印 (pjp-spaces)](#herdr-app-の印-pjp-spaces))

見送るとき (1・2 で上げないと決めたとき): `nix/pkgs/herdr-core/skipped-versions.txt` に「app か core・版・理由」を 1 行足して commit する
(`app 0.1.14 core の generation 2 と組まないと話せない` など)。その版は runner も script も知らせなくなり、もっと新しい版が
出るとまた知らせる。固定した版以下になった行は消してよい (PR の `version` の job が知らせる)。

### 固定した版の成果物が変わったとき

`check-herdr-app-version.sh` (PR なら `version` の job) が「成果物の sha256 が、固定した値と違う」で落ちたら、公開の後で `releases.herdr.dev` の
成果物が差し替えられている (正しい直しでも、汚染でもありうる)。固定した版を上げる PR で落ちたなら、先に、書いた値の写し間違いを見る。

- `Install-HerdrApp` は sha256 が合わない成果物を入れないので、新しいマシンにはその版を入れられなくなる。入っているマシンはそのまま
- 固定した値を今の値に書き換えない (差し替えられた中身を受け入れることになる)。herdr の repo の issue・release notes で差し替えのわけを
  確かめ、分からなければ、ほかの版 (前の版か、7 日たった次の版) に固定を移す
- core の Linux の成果物が差し替えられると、その store path をまだ持っていない Linux のホストは switch が落ちる (持っているホストは
  そのまま)。急いで setup を通すなら、そのホストで `dotfiles.herdrCore.enable = false` にする
  ([`nix/README.md`「herdr-core (hc) を Nix で入れる」](../nix/README.md#herdr-core-hc-を-nix-で入れる))

### herdr-app を外す

`Install-HerdrApp -Uninstall` で、公式の置き場所に置いたものと、dotfiles のフィード・環境変数だけを外す。runner からは打たない (人が打つときだけ)。

| 外すもの | 残すもの |
| --- | --- |
| `%LOCALAPPDATA%\Programs\herdr-app` と、自己更新の途中の `herdr-app.old`・`herdr-app.new`・`herdr-app.new.json`・`herdr-app.download` | 設定と mod (`~/.config/herdr-app`) |
| `Herdr.lnk` (app を指しているときだけ) | core の状態 (`%LOCALAPPDATA%\herdr-core`) と設定 (`%APPDATA%\herdr-core`) |
| ユーザーの PATH の app と core の行 | 別の場所を指す `Herdr.lnk`・公式と違う置き場所 (winget など) の core |
| `%LOCALAPPDATA%\Programs\herdr-core` を丸ごと (`hc.exe`・`conpty\`・`hc update` の残りも) | フィードを指していない `HERDR_RELEASES_URL` (揃えるときにフィードの URL に替えているので、残るのは後から自分で置き直したときだけ) |
| フィード (`%LOCALAPPDATA%\dotfiles\herdr-releases`) と、フィードを指す `HERDR_RELEASES_URL` | `%LOCALAPPDATA%\dotfiles` のほかのファイル |

- app か core が動いていると (置き場所の下の exe から起動したプロセス。core の conpty の `OpenConsole.exe` も数える)、何も外さずに
  PID とコマンドラインを出して終了コード 1 で止まる。app の窓を閉じ、出てくる `herdr-core.exe server stop` を打ってから打ち直す。
  core を止めると、その中の terminal と、そこで動いているもの (agent など) も終わるので、止めるのは人
- 動いているかは `Win32_Process` の実行ファイルのパスで見る。パスが読めないプロセス (管理者で動いている、など) は、名前が
  `herdr-app.exe`・`herdr-core.exe`・`hc.exe` なら動いているものに数える (公式と違う置き場所のものでも止まる。止めてから打ち直す)
- 一度でも開いた app は、窓を閉じても core が裏で動き続ける (terminal を残すため)。外す前に `server stop` が要る
- 消すときはリンク (junction・symlink) の先をたどらない (リンクだけを消す)。公式の置き場所の外は消さない
- PATH は外した行のほかは変えない。ただし入れるときに、前からあった末尾の `;` は落ちている (公式と同じ足し方)
- 外したものと残したものを出し、読み直して外しきれたかを確かめる (残っていれば終了コード 1)
- `[herdr]` の `coreAtLogon`・`denySshCoreStart` を書いたホストでは、先にその値を消して `dotfiles apply` を流す (残した task は、ログオンのたびに、
  もう無い `herdr-core.exe` を起こそうとし、残した権限は、入れ直した後も SSH からの起動を断る)
- dotfiles が管理する間は、外した後の `dotfiles apply` が入れ直す (runner の手順 `herdr-app` は app が無ければ入れる)。入れ直させたくないとき
  (winget に移るなど) は、次の「winget に載ったら」の順で進める
- `Install-HerdrApp` は隣の固定した版のファイル (`herdr-releases.json`) を読むので、それが無いと `-Uninstall` も終了コード 2 で止まる。配り直すか
  (`dotfiles apply`)、repo の `nix/pkgs/herdr-core/releases.json` を `-ReleasesFile <Windows のパス>` で渡せば外せる

### winget に載ったら

herdr-app が winget に載ったら、dotfiles の管理を winget の形 (ntn・ghq などの [winget の portable の道具](#winget-の-portable-の道具) と同じ) に移せる。

1. dotfiles を winget の形に替える PR を merge する。`Install-HerdrApp.ps1` を winget の形 (`-Version`・pin・`-Check`) に書き換えて
   bootstrap も合わせ、CI の `herdr-app-installers` と `herdr-app/upstream-installers.txt` を外して `winget-versions` に足す。替えた
   script には、公式の置き場所の残りを見つけたら ⚠ で外し方を出させると、外し忘れた PC に気付ける
2. 各 PC で、dotfiles を pull する前に、app の窓を閉じて `herdr-core.exe server stop` を打ち (core の中の terminal も終わる)、今の
   `Install-HerdrApp -Uninstall` で外す (設定は残るので、winget で入れた app がそのまま読む。フィードと環境変数も外れる)
3. `dotfiles --self-update apply` を流す (winget で入る)。2 と 3 の間に、clone を進めずに `dotfiles apply` を流さない (今の runner の手順が公式の
   置き場所に入れ直す)

移る前に確かめること:

- winget のパッケージが portable (zip) か installer か、置き場所はどこか
- 自分で上がる app と winget の記録のずれ。app は置き場所の隣に `.new` を作ってフォルダごと差し替えるので、winget の portable の
  置き場所でも中身が替わり、`winget list` の版と中身がずれる (`winget pin` では止まらない)。core も、`hc update` が winget の置き場所を
  断らずに上書きする。winget に移っても上がる先を決めたいなら、`HERDR_RELEASES_URL` のフィードは winget の形でも使える
- core まで winget (`Herdr.HerdrCore`) に替えるかは、上のずれを見てから決める

### 公式の install.ps1 が変わったとき

`Install-HerdrApp.ps1` は公式の install.ps1 を流さずに同じ置き場所・手順を踏むので、公式が置くもの・置き場所・手順を変えると、入れるもの・
外すものが黙ってずれる。そこで `herdr-app/upstream-installers.txt` に、写した中身の sha256 を書いておき、herdr-app を上げるときに、公式の
install.ps1 を落として比べる ([固定した版を上げる](#固定した版を上げる)の 4)。`herdr-app-installers` の `installers` の job も、固定した版・
`Install-HerdrApp.ps1`・この記録などを変える PR で同じものを流し、変わっていれば落ちる (落とせなかったときも落ちる)。

```sh
nix/scripts/check-herdr-app-installers.sh   # 0 = 変わっていない、1 = 変わった、2 = 確かめられなかった
```

変わったら:

1. script の出力 (PR なら job の summary) で、変わった URL と差分を読む所を見る (`upstream-installers.txt` の 3 列目。app は `herdrdev/herdr-app`、core は
   `herdrdev/herdr-core` の `distribution/install.ps1` の履歴。配る中身は、その repo の default branch のファイルと同じ)
2. 置くもの・外すもの・置き場所・手順の変化を `Install-HerdrApp.ps1` に合わせ (`-Uninstall` が外すものと、この節の表も)、テストを流す。
   `HERDR_RELEASES_URL` の扱いが変わっていないかも見る
3. `upstream-installers.txt` の sha256 を今の値にする (合わせることが無くても書き換える。読んだ印)。PR で `herdr-app-installers` が通るのを見る

### Install-HerdrApp.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する。Windows PowerShell 5.1 でも動かす (sha256 は `Get-FileHash` を使わず、
  公式と同じく .NET で求める。PowerShell 7 から起こした 5.1 では `Get-AuthenticodeSignature` のモジュールを読めないので、`$PSHOME` から
  読み直す)
- 遠くの script を流さない (`irm`・`iex`・`Invoke-Expression` を使わない)
- 署名の合わない exe は動かさない (`--version`・`update --from`・`server stop` を打たない)。署名は先に見る
- 消すのは `Remove-HerdrAppTree` で (リンクの先をたどらない)。`Remove-Item -Recurse` がリンクをたどるかは PowerShell の版で違う
- 副作用の無い関数 (固定した版の書き方・フィードの中身・署名の照らし方・揃えるときの計画・PATH の足し引き・状態の表・外す計画) と、Windows に
  触る関数を偽物に替えた流れは `herdr-app/Install-HerdrApp.Tests.ps1` で確かめる。Linux の pwsh で流すので Windows には触らない
  (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/herdr-app/Install-HerdrApp.Tests.ps1
  ```

- ダウンロード・署名・レジストリ・ショートカット・プロセスに触る部分は、実機で `-Check`・本番・`-Uninstall` を打って確かめる

## OpenSSH

WSL の `ssh` は Windows の `ssh.exe` (`C:\Program Files\OpenSSH`) を呼んで 1Password の agent に
つなぐ ([ADR 004](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/004_nix_wsl_ssh_wrapper_20260811T124616JST/README.md))。その OpenSSH の版を、
winget の `Microsoft.OpenSSH.Preview` で固定する。固定する版は
`win/pins.json` の `tools.openssh.version` (今は `10.4.0.0`) の 1 か所だけに書く。

固定した版に入れ替えるのは、道具の switch `windowsOpenssh` が on のホストだけ (ホストの値の `[tools] windowsOpenssh = true`)。グループ `all` では on、`minimum` では off。Windows には OpenSSH (Windows の機能。
`C:\Windows\System32\OpenSSH`) が初めから入っていて、WSL の `ssh` の wrapper (`ssh.exe` を PATH で引く) も runner の `git-config` が書く
`core.sshCommand` も、固定した版が無ければそれを使う。版を上げるのは minimum の役目にしない (入れるときに UAC の確認が出て、Windows Installer の
不調な PC では落ちる)。off のホストでは、runner の手順 `openssh` は流れず (↷)、`pin-updates` も OpenSSH の
新しい版を確かめない。`Install-OpenSSH.ps1` は off のホストにも配る (手で `Install-OpenSSH -Check` を打てる)。off に戻しても、入れた版は消さない
(外すなら `winget pin remove --id Microsoft.OpenSSH.Preview` の後に `winget uninstall --id Microsoft.OpenSSH.Preview`。sshd を入れたホストでは先に
[sshd を止める・外す](#sshd-を止める外す))。sshd ([sshd](#sshd)) は固定した版の MSI に Server を足すので、`windowsSshd` を on にするホストは
`windowsOpenssh` も on にする。

| 打つもの | すること |
| --- | --- |
| `Install-OpenSSH -Check` (PowerShell) | 差を出すだけ。管理者は要らない。揃っていれば終了コード 0、入っていなければ 3、ほかの差があれば 1 |
| `Install-OpenSSH -IfMissing` (PowerShell) | 入っていなければ固定した版を入れる (UAC が 1 回出る)。ssh-agent を止めて無効にし、pin も足す。入っていれば `-Check` と同じ。入れたあとは、1Password の鍵が見えなくても成功にする (新しい PC ではまだ 1Password を入れていない) |
| `Install-OpenSSH` (PowerShell) | 揃える。直すことがあるときだけ UAC が 1 回出る |
| `-NoOnePassword` を足す (PowerShell) | 1Password の SSH agent を使わないホスト向け。入れた・揃えた後に `ssh-add -l` で 1Password の鍵を見ず、1Password の案内も出さない (引数なしの「揃った」も鍵で決めない)。runner の手順 `openssh` は、ホストの値の道具の switch `onePassword` が off なら `-Check` にも `-IfMissing` にも付け、直し方のコマンドにも添える |
| `dotfiles apply` (runner の手順 `openssh`。order 96) | `-Check` を流し、入っていなければ `-IfMissing` で入れ (UAC が出る。待つのは 600 秒まで)、差があれば ⚠ で知らせる (揃えはしない) |
| `nix/scripts/check-winget-version.sh openssh` (WSL・CI) | 固定した版を winget の版の一覧と比べ、新しい版があれば知らせる ([後述](#openssh-の新しい版が出たとき))。GitHub Actions の `winget-versions` は、PR で固定した版が winget にあるかだけを確かめる (`--pinned-only`) |

- UAC で管理者に昇格し直すのは、今の pwsh (`Install-Sshd` も同じ)。ただし今の pwsh が MSIX なら MSI の pwsh で昇格し直し、MSI の pwsh も無く
  普段のアカウントが管理者でなければ、UAC を出さずに止めて bootstrap を流し直すよう ※ で出す (UAC の確認で別の管理者のアカウントの資格情報を
  入れると、昇格した側で MSIX の pwsh を起こせない)。昇格した側で winget が見つからなければ、そのアカウントと登録の手を ※ で書いて止まる
  ([PowerShell 7 の MSIX の限り](#powershell-7-の-msix-の限り))

揃えるときにすること:

1. 入っている版 (`ssh.exe` の FileVersion) と固定した版を比べ、`winget upgrade` か `install` に
   `--version` を付けて揃える。upgrade には `--include-pinned` も付け、3 で足した pin を越える (付けないと、版を名指しした upgrade は
   pin に止められる。[winget の pin](#winget-の-pin))。下げるときは MSI が「新しい版が入っている」で止めるので、先に `uninstall` する。
   どれにも `--custom ADDLOCAL=Client` を付け、sshd は入れない。ただし `Install-Sshd.ps1` が Server を足したマシン (`sshd.exe` がある) では
   `ADDLOCAL=Client,Server` にして Server を残す (ADDLOCAL を渡すと MSI は前の版の機能を引き継がないので、Client だけで上げると sshd が消える)。
   上げ直した MSI は 22 番の受信の許可を有効に戻すので、終わったら `Install-Sshd` で揃える ([sshd](#sshd))
2. ssh-agent サービスを停止・無効に戻す。MSI の更新は ssh-agent を「自動・実行中」で作り直し、1Password と
   `\\.\pipe\openssh-ssh-agent` を取り合う ([Win32-OpenSSH#2057](https://github.com/PowerShell/Win32-OpenSSH/issues/2057))。
   ssh-agent はクライアント側の部品でもあるので、`ADDLOCAL=Client` でも入る
3. `winget pin add` で `winget upgrade --all` から外す (版を名指しした `winget upgrade --id …` も、`--include-pinned` が無ければ止める)
4. 読み直して、版・ssh-agent・pin と、`ssh-add -l` で 1Password の鍵が見えるかを確かめる

- 入れ替える (上げる・下げる) ときに `ssh.exe` などが動いていると、閉じるよう出して止まる (`-Force` で進む)。
  使用中のファイルは再起動まで置き換わらないことがある。入っていない PC に入れるときは、置き換えるファイルが無いので見ない
  (Windows の機能の OpenSSH (`System32\OpenSSH`) の `ssh.exe` が動いていても入れられる)
- 新しい PC では、`dotfiles apply` の手順 `openssh` (96) が入れるところまでする。1Password の SSH agent はまだ無いので、鍵は
  1Password を入れて SSH agent を有効にしてから `Install-OpenSSH -Check` で確かめる (Windows の ssh-agent サービスは、
  入れたときに止めて無効にしてある)。流れは [`nix/README.md`「新しい WSL の PC」](../nix/README.md#新しい-wsl-の-pc)
- 終わったら WSL で `ssh.exe -V` と `ssh-add -l` を確かめる。鍵が見えなければ、1Password をトレイから
  終了して起動し直す
- 版を変える・新しい版を見送るときは、次の「OpenSSH の新しい版が出たとき」の手順で
- 手元でも、`-Check` の「winget の最新版」と ※ の行で新しい版が出たことが分かる (`dotfiles check` で流したときだけ)

### OpenSSH の新しい版が出たとき

固定した版より新しい版が winget に載り、GitHub に出て 7 日たつと、runner の `pin-updates` が知らせる
([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。手で確かめる script と見送りの一覧は
[winget の新しい版を確かめる](#winget-の新しい版を確かめる)。

- 出た日は、GitHub の release (prerelease を除く) から取る。tag の形は揃っていない
  (`v9.8.3.0p2-Preview` / `10.0.0.0p2-Preview`) ので、winget の版とは `OpenSSH-Win64-v<版>.msi` の名前で突き合わせる。
  GitHub の release から winget に載るまでは、これまで 5 時間〜4 日だった
- `check-winget-version.sh openssh` は、GitHub に出た版が 30 日たっても winget に無いと知らせる。パッケージ ID の移動を捕まえるため
  (2024-10 に Preview ができてから、Beta には新しい版が来なかった) で、runner の知らせには出ない。`winget search OpenSSH` で今のパッケージ ID を
  確かめ、移るなら `git grep Microsoft.OpenSSH.Preview` で出る所 (`Install-OpenSSH.ps1` の `$packageId` と状態の表の
  見出し・runner の見分け・テスト) と固定した版を直す
- 同じ script は、GitHub の最新の release に `OpenSSH-Win64-v<版>.msi` が無いと、猶予を置かずに知らせる (名前の付け方が変わると、
  版も出た日も引けない)

上げるとき:

1. `nix/scripts/windows-pin-updates.sh --candidates openssh` で、新しい版と release notes の URL を見る
2. release notes を読む。ssh-agent・named pipe・MSI (サービスの作り直し) に触る変更が無いかを見る
3. 入れずに試す ([TKT-107](https://app.notion.com/p/Windows-ssh-exe-Win32-OpenSSH-3f079149a66f8153877df4a8e87ed0d7) で通した形)。
   release の `OpenSSH-Win64.zip` を使い捨ての場所に展開し、sha256 を release の digest
   (`gh api repos/PowerShell/Win32-OpenSSH/releases/tags/<tag>` の `assets[].digest`) と照らしてから、
   WSL でその `ssh.exe` を直に流す:
   - `ssh.exe -V` (版と LibreSSL)
   - `ssh.exe -G <host>` (Windows 側の config が Include 込みでエラー無く読める)
   - `ssh-add.exe -l` (1Password の鍵が見える)
   - GitHub へつなぐ (`ssh.exe -T git@github.com`)
4. `win/pins.json` の `tools.openssh.version` と、「OpenSSH」の冒頭の「今は」を新しい版にし、
   `Install-OpenSSH.Tests.ps1` を流して PR を出す (`winget-versions` が、書いた版が winget にあるかを確かめる)
5. merge したら、Windows で `dotfiles --self-update apply` を流す (差が ⚠ で出る)。Windows で動いている `ssh.exe`
   (ssh の接続など) を閉じてから、`Install-OpenSSH` で揃える
   (UAC が 1 回出る)
6. WSL で `ssh.exe -V`・`ssh-add -l`・GitHub への ssh を確かめる。鍵が見えなければ、1Password を
   トレイから終了して起動し直す

見送るとき (2・3 で合わないと分かったとき):

- `openssh/skipped-versions.txt` に「版 理由」を 1 行足して commit する。その版は知らせなくなり、
  もっと新しい版が出ると、その版が GitHub に出て 7 日たってからまた知らせる。固定した版以下になった行は消してよい
- `-Check` の ※ の行は見送っても出続ける (winget に新しい版があるのは事実なので)

### Install-OpenSSH.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (版の比べ方・winget の出力の読み方・winget の引数・状態の表) は
  `openssh/Install-OpenSSH.Tests.ps1` で確かめる。Linux の pwsh で流すので Windows には触らない
  (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/openssh/Install-OpenSSH.Tests.ps1
  ```

- winget の引数 (`Get-WingetCommands`) の upgrade には `--include-pinned` を付け、install・uninstall には付けない
  ([winget の pin](#winget-の-pin)。試験が確かめる)
- `Invoke-Winget` は、コンソールの文字コードが UTF-8 でなければ、winget を打つ間だけ UTF-8 にして読む (winget は管へ UTF-8 で書く)。UAC で昇格し直した
  子 (`-LogPath`) の窓と手で打った窓は CP932 で、そのまま読むと進み具合の帯 (█▒) が「笆遺毎」に化けて除けず、昇格した側の行 (`[管理者]`) に残った。
  runner は UTF-8 にしてから流すので替えない。winget を打つほかの ps1 (`Install-Sshd.ps1`・`Install-Tailscale.ps1`・`Install-Agy.ps1`・`Install-Thorium.ps1`・`Install-Orca.ps1`・`Install-Glab.ps1`・`Install-AwsCli.ps1`・`Install-Chrome.ps1`・`Install-1Password.ps1`・`Install-WingetApp.ps1`・`Remove-OneDrive.ps1` と、winget の portable の
  道具の共通の枠 `win/winget/WingetPortable.ps1` など 17 本) の `Invoke-Winget` も同じ本文にそろえてあり、`Install-OpenSSH.Tests.ps1` が突き合わせ、持つ
  ps1 の数 (bootstrap と合わせて 18 本) も数える (直すときは全部を直す。winget を打つ ps1 を足したら、この本文を写して試験の数を直す。winget の
  portable の道具は写さずに枠を使う)。昇格した側で winget が見つからないときの `Format-WingetMissingNote` も、
  bootstrap・`Install-OpenSSH.ps1`・`Install-Sshd.ps1` で同じ本文にそろえてあり、同じ試験が突き合わせる
- `-Check` の終了コードと締めの文 (`Get-OpenSshExitCode`・`Get-OpenSshCheckMessage`) は、96 (runner の `runner/src/steps/ps1.rs`) が読む。変えるときは
  向こうも直す
- winget やサービスに触る部分は、実機で `-Check` と本番を打って確かめる

## ssh の設定

1Password を使う WSL のマシンでは、WSL の `ssh` は Windows の `ssh.exe` を呼ぶ ([OpenSSH](#openssh))。
`ssh.exe` が読むのは Windows 側の `%USERPROFILE%\.ssh\config` なので、そこにも WSL と同じ形を置く
(経緯は [ADR 016](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/016_ssh_config_from_dotfiles_private_20261012T131912JST/README.md))。
`manifest.toml` では配らず、runner の `ssh-config` (order 91) が `dotfiles apply` のたびにコピーする ([runner の手順](#runner-の手順)。
記録は `%LOCALAPPDATA%\dotfiles\state\windows-ssh-config.deployed.json`)。

| Windows 側 | 中身 | 出所 |
| --- | --- | --- |
| `%USERPROFILE%\.ssh\config` | `Include config.d/*.ssh_config` の 1 行と、説明のコメント | runner が置く |
| `%USERPROFILE%\.ssh\config.d\<名前>.ssh_config` | 接続先 | private な dotfiles-private の `ssh/` からコピー |
| `%USERPROFILE%\.ssh\config.d\00-op-reason-ssh-relay.ssh_config` | どの接続先にも効く `IdentityAgent \\\\.\pipe\op-reason-ssh-agent` (op-reason の SSH の中継)。ホストの値の `opReasonSshRelay` が on のホストだけ | runner の `ssh-config` が置く ([SSH の中継](#ssh-の中継)) |
| `%USERPROFILE%\.ssh\config.d\` のほかのファイル | マシン固有の接続先 | my-cloud の `ssh-config.sh` などが書く。runner は触らない |

- `config.d` はファイル名の順に読まれ、同じキーは先に読んだ値が効く (WSL と同じ)
- 前は `Include` の後ろに `Host *` の `SetEnv PJP_SSH_CLIENT=%u@%L` も書いていた (ssh 先の herdr が「同じマシンから来た接続」を
  見分けるのにこの PC を名乗るためのもの。[ADR 025](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/025_herdr_agent_borrow_20261020T210555JST/README.md))。
  受け取る側の仕組み (Linux の ssh の agent の固定名) を旧 herdr とともにやめ、Windows の herdr の TUI もやめたので外した
  ([herdr の TUI をやめた](#herdr-の-tui-をやめた))。前の版 (`SetEnv` つきの `config`) は、記録と同じ中身なら正本の更新として上書きされる
- 置いたファイルは、中身の sha256 を記録 (上の `windows-ssh-config.deployed.json`) に覚える。
  正本が変われば上書きし、正本から消えれば消す
- 旧経路が置いた `Include ~/dotfiles/ssh_config` の 1 行だけの `config` は、衝突にせず置き換える
- SSH の中継を使うホスト (ホストの値の `opReasonSshRelay` が on) では、runner の `ssh-config` が `config.d` の最初に読まれる
  `00-op-reason-ssh-relay.ssh_config` に中継の `IdentityAgent` を書く (接続先ごとの `IdentityAgent` より先に効く。dotfiles-private の `ssh/` には同じ名前を
  置かない)。`config` は変えない。置く前に中継が答えるかを見て、初めてで答えなければ置かずに ⚠、前に置いたものがあれば
  消さずに ⚠ を出す (細部は [SSH の中継](#ssh-の中継))。switch を切れば、記録どおりに消す
- 書いたあとに `ssh.exe -v -G nonexistent.invalid` を流し、`config` と置いたファイルが読まれること、
  旧 clone (`C:\Users\<名前>\dotfiles`) の `ssh_config` を読んでいないことを確かめる。アクセス権で弾かれる
  (`Bad owner or permissions`)・設定の誤りで読み終えられない、などがあれば ⚠ の枠で出して止まる。
  ssh.exe を呼べない・応答しないときは、手で打つコマンドを出して進む
- PowerShell で `ssh`・`scp`・`sftp` の後に Tab を押すと、ここに置いた `Host` の名前が候補に出る ([ssh の Host の補完](#ssh-の-host-の補完))

### ssh の設定が衝突したら

Windows で `config` や dotfiles のファイルを直していたら、触らずに diff を出して止まる。置いた記録が無いのに
中身の違うファイルが先にある (初めて配るマシンで、手で書いた `config` など) ときも同じで、「置いた記録が無く」と
出る。どちらかで解く。

1. Windows 側の中身を dotfiles-private の `ssh/` へ取り込み、commit して push する。`config` に手で書いた
   `Host` は `config.d\<名前>.ssh_config` へ移す
2. 上書きする。元は `<名前>.dotfiles-bak-<日時>` に退避される (`*.ssh_config` で終わらないので読まれない)

```powershell
dotfiles apply --steps ssh-config --force
```

判定だけなら `dotfiles check --steps ssh-config`。退避の名前の日時は UTC (末尾に `Z`。`config.dotfiles-bak-20261120-003512Z` など)。

### github.com の known_hosts

runner の手順 `ssh-known-hosts` (order 91。`ssh-config` と同じ道具の switch `pjpPrivateRepos`) は、GitHub が公開している SSH のホスト鍵 (clone の
`openssh/github-known-hosts`。ed25519・ecdsa・rsa の 3 つ) のうち、`%USERPROFILE%\.ssh\known_hosts` に足りないものを末尾に足す。初めて github.com に ssh で
つなぐとき (ssh の URL の git clone・ghq get) に、ホスト鍵を確かめる問いで止まらず、偽の相手にも気づけるようにする。

- 鍵の行のホストの欄は `github.com,ssh.github.com,[ssh.github.com]:443`。ssh の設定で github.com を 443 番へつなぐ (`Hostname ssh.github.com`・`Port 443`) と、
  ssh は `known_hosts` を `[ssh.github.com]:443` の名前で引くため (GitHub の文書「HTTPS ポートを介して SSH を使用する」のとおり、鍵は github.com と同じ)
- 鍵 (種類と base64) ごとに、同じ鍵の行が名前をそのまま書いて受け持っていないホストだけを、1 行にして足す (行が分かれていても、大文字小文字が
  違っても受け持つ。前に `github.com` だけの行を足した PC には、`ssh.github.com,[ssh.github.com]:443` の行を足す)。`HashKnownHosts` で名前を隠した行・
  ワイルドカード・否定の名前は読まないので、その行しか無ければ名前を書いた行を足す (同じ鍵の行が重なっても ssh は困らない)。ほかの行は変えない。
  `known_hosts` と `.ssh` が無ければ作る
- GitHub が 2023-03-24 に替えた前の RSA の鍵 (秘密の鍵が漏れた鍵。指紋 `SHA256:nThbg6kXUpJWGl7E1IGOCspRomTxdCARLviKw6E5SY8`) が残っていれば、⚠ (manual)
  で `ssh-keygen -R github.com` を案内する (runner は消さない。消した後の apply で今の鍵を足し直す)
- 鍵の値は GitHub の文書「GitHub の SSH キーのフィンガープリント」と `https://api.github.com/meta` の `ssh_keys` と同じ。runner の試験
  (`runner/src/steps/ssh_known_hosts.rs`) が、3 つの鍵の指紋を GitHub の公開している値と突き合わせる。GitHub が鍵を替えたら、`openssh/github-known-hosts` と
  試験の指紋を直す (`gh api meta --jq '.ssh_keys[]'`・`gh api meta --jq '.ssh_key_fingerprints'`)

## port forwarding (pf)

PowerShell 7 で `pf` を打つと、ssh の Host と port の組を選んで、`ssh -NT -o ExitOnForwardFailure=yes -L … <Host>` を
いまの PowerShell の中で張る ([設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-11-07-pf-port-forward-design.md))。
画面は PowerShell だけで描く (fzf も PowerShell Gallery のモジュールも入れない)。Windows PowerShell 5.1 では動かない (5.1 にも
`dotfiles.ps1` を読ませていれば、`pf` を打つと版が違うと出て止まる)。WSL・Linux の版は無い。

```text
pf  Host を選ぶ  › web
───────────────────────────────────────
> web-prod        前回: 3000 15432
  web-staging
───────────────────────────────────────
↑↓ 選ぶ  Enter 決める  Esc やめる  (文字を打つと絞り込む)
```

```text
pf  web-prod
───────────────────────────────────────
> [x] 3000  → localhost:3000  front
  [ ] 8080  → localhost:8080  api       使用中
  [x] 15432 → db:5432         postgres  この PC
  ssh の設定でも張る: 6000
───────────────────────────────────────

Space 切り替え  a 足す  e 直す  d 消す  Enter つなぐ  Esc 戻る
```

| 打つもの | すること |
| --- | --- |
| `pf` | Host を選ぶ画面から始める |
| `pf <Host>` | ssh の設定の Host と同じ名前 (大文字小文字は問わない) なら、port を選ぶ画面から始める (Esc でやめる)。違えば、その文字列で絞り込んで Host を選ぶ画面を開く (語を並べた `pf web prod` は空白でつないで絞り込む) |

- Host の一覧は `%USERPROFILE%\.ssh\config` と、そこから `Include` するファイル (`config.d\` など) の `Host` から作る。
  ワイルドカード (`*`・`?`・`!`) を含む名前は出さない。最近つないだ Host を上に出し、前回つないだ port を添える
- Host を選ぶ画面は、文字を打つと絞り込む (空白で区切った語が、どれも名前に含まれる Host だけ)。Backspace で 1 字消し、
  Ctrl+U で空にする。↑↓ (Ctrl+P・Ctrl+N) で選び、Enter で決め、Esc・Ctrl+C でやめる
- port を選ぶ画面は、前回つないだ組にチェックを付けて開く (初めての Host では全部)
  - 「使用中」は、手元でもう待ち受けている port。チェックしたまま Enter を押すと、つながずに知らせる
  - 「この PC」は、その PC で足した・直した組 (共有の組に無い・共有の組と中身が違う)
  - 「ssh の設定でも張る」は、その Host の ssh の設定にある `LocalForward`・`DynamicForward` (`ssh -G <Host>` で読む)。ssh は
    設定の転送も一緒に張るので、その port が使用中のとき・同じ port にチェックがあるときも、つながずに知らせる
  - Windows が予約した port の範囲 (Hyper-V・WSL・Docker が取る。`netsh interface ipv4 show excludedportrange protocol=tcp` で
    見る) は「使用中」と出ない。そこに入る port は、ssh が bind の誤りで落ちる
- つなぐと、打つコマンドを 1 行出してから、いまの PowerShell の中で ssh を動かす。タブの名前を `pf: <Host>` にし、Ctrl+C で
  止めたら戻す。ssh が自分で終わったとき (つながらない・切れた) は、終了コードを 1 行出す。張った転送の一覧・ほかの窓からの
  止め方・切れたときのつなぎ直しは無い

| キー (port を選ぶ画面) | すること |
| --- | --- |
| ↑ ↓ | 選ぶ |
| Space | チェックを切り替える |
| a | 組を足す (下の書き方で打って Enter。Esc でやめる。足した組にはチェックが付く) |
| e | 選んだ組を直す (今の書き方が入って開く) |
| d | 選んだ組を消す (共有の組は、その PC でだけ隠す) |
| Enter | チェックした組でつなぐ |
| Esc | Host を選ぶ画面へ戻る (`pf <Host>` で始めたならやめる) |
| Ctrl+C | やめる |

### 組の書き方

`ssh -L` と同じ形に、空白を空けてメモを続ける。pf の画面で足す・直すときも、dotfiles-private のファイルも同じ書き方。

| 書くもの | 手元 | つなぎ先 (向こうのマシンから見た名前) |
| --- | --- | --- |
| `3000` | 3000 | `localhost:3000` |
| `13000:3000` | 13000 | `localhost:3000` |
| `15432:db:5432 postgres` | 15432 | `db:5432` (メモは `postgres`) |

- port は 1〜65535。つなぎ先の IPv6 は `[::1]` のように囲む。bind_address (`127.0.0.1:3000:…`) と Unix ソケットは書けない
- 1 つの Host の中で、手元の port は重ねない (ssh は同じ手元の port を 2 つ張れない)。pf は組を手元の port で見分ける

### 組の置き場所

| ファイル | 中身 | 書くもの |
| --- | --- | --- |
| dotfiles-private の `ssh/port-forward.toml` | 共有の組の正本 (`[hosts]` の下に `<Host 名> = ["3000", …]`) | 手で書いて commit・push する |
| `%USERPROFILE%\.config\port-forward\hosts.json` | 共有の組 (正本を JSON にしたもの) | runner の `port-forward` (order 99)。pf は書かない |
| `%USERPROFILE%\.config\port-forward\local.json` | その PC で足した・直した・隠した組と、前回つないだ port・最近つないだ Host | pf |

- 共有の組を足す・直すときは、dotfiles-private の `ssh/port-forward.toml` を直して `dotfiles check --steps port-forward` で確かめ、commit・push して、
  各 Windows の PC で `dotfiles --self-update apply` (dotfiles-private の clone を進めてから `dotfiles apply`) を流す。Host 名は ssh の設定と同じ綴りで書き、
  `.` を含むときは `"…"` で囲む (囲まないと TOML の入れ子の表になり、止まる)

- pf の画面で足した組は local.json に残り、dotfiles-private へは書き戻さない (共有したくなったら正本に書く)
- 共有の組を画面で直す・消すと、その PC でだけ上書きする・隠す。共有と同じ中身に直す・隠した port を a で足し直すと、共有の組に戻る
- pf は組を変えるたびに local.json を読み直してから書く (別の窓で開いた pf の変更を消さない)。local.json が読めないときは、
  上書きせずに止まる (直すか消してから打ち直す)。hosts.json が読めないときは、注意を 1 行出して共有の組なしで開く

| 打つもの (PowerShell) | すること |
| --- | --- |
| `dotfiles apply --steps port-forward` | 写す (`dotfiles apply` でも毎回流れる) |
| `dotfiles apply --dry-run --steps port-forward` | 判定だけ見る |
| `dotfiles apply --steps port-forward --force` | 衝突でも、元を `hosts.json.dotfiles-bak-<日時>` (日時は UTC。末尾に `Z`) に退避して上書きする |
| `dotfiles check --steps port-forward` | 正本の書き方と、Windows の側を確かめる (何も書かない) |

- 写すのは `pjpPrivateRepos` のホストだけ。dotfiles-private が無い・正本が無いマシンでは何もしない (置いてある hosts.json も消さない)
- runner は正本を Rust の TOML の読み手で読む
- 正本に書き方の誤り・手元の port の重なりがあると、何も書かずに誤りを全部並べて止まる (その手順の行が ⚠)
- 置いた中身の sha256 を `%LOCALAPPDATA%\dotfiles\state\windows-port-forward.deployed.json` に覚える。hosts.json を Windows で書き換えて
  いた (か、置く前からあった) ら、触らずに diff を出して止まる (衝突)。Windows 側の中身を正本へ取り込んで commit・push するか、`--force` で解く

### Start-PortForward.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 書き方の解釈・ssh の設定の読み取り・重ね方・キーの読み分け・描いた行・ファイルの読み書きは
  `port-forward/Start-PortForward.Tests.ps1` で確かめる。Linux の pwsh で流すので Windows には触らない
  (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/port-forward/Start-PortForward.Tests.ps1
  ```

- ssh の設定の行の分け方 (`Split-SshConfigLine`) と Host の名前の選び方 (`Get-SshConfigHost`) を直すときは、`dotfiles.ps1` の
  [ssh の Host の補完](#ssh-の-host-の補完) (`Split-DotfilesSshConfigLine`・`Get-DotfilesSshConfigHost`) も見る (5.1 でも動くように写して持っている)
- 画面は Linux の pwsh でも動かして見られる。`-HomeDir` で `.ssh/config` と `.config/port-forward/` を探す家を、`-Ssh` で動かす
  ssh を差し替え、tmux の中で起こして `send-keys` と `capture-pane` で見る。偽の ssh は、受けた引数を出して待つ script でよい
  (`-G` を受けたら、設定の転送を `localforward 6000 [localhost]:6000` の形で出す):

  ```sh
  tmux new-session -d -s pf -x 100 -y 20 \
    "pwsh -NoProfile -File win/port-forward/Start-PortForward.ps1 -HomeDir /tmp/pf-home -Ssh /tmp/pf-home/fake-ssh"
  ```

- Windows で見るのは、Windows Terminal での崩れ (全角の幅・色・`›` や日本語が `?` にならないか)・タブの名前・Ctrl+C で止めたあとの
  戻り。画面は `[Console]::Write` で描き、その間だけ `[Console]::OutputEncoding` を UTF-8 にしている (console のコードページの
  ままだと、en-US の 437・ja-JP の 932 に無い文字が `?` になる。Linux の pwsh のテストでは見えない)

## PowerToys

`powertoys/keyboard-manager/` は PowerToys の Keyboard Manager の割り当てで、manifest で配る。
IME のキー設定の F13 ([Google 日本語入力](#google-日本語入力)) は、ここの CapsLock → F13 が前提になっている
([TKT-139](https://app.notion.com/p/Windows-Google-dotfiles-win-3f679149a66f81b1a592d85d7300a62b))。

| ファイル | 中身 |
| --- | --- |
| `default.json` | エンジンが読む割り当て。CapsLock (VK 20) → F13 (VK 124)、左 Shift + 英数 (VK 160 + 240) → CapsLock |
| `editorSettings.json` | 新しいエディタ (WinUI 3) が持つ割り当ての一覧。エンジンは読まない |

- **PowerToys が書いたバイト列のまま置く。** `default.json` は改行の無い 1 行、`editorSettings.json` は
  CRLF で、どちらも末尾に改行が無い。エディタで同じ内容を保存し直してもバイト列が変わらず、衝突に
  ならない。`.gitattributes` (改行を変えない) と `.editorconfig` (末尾に改行を足さない・CRLF) で守っている
- 配ったあと、続く runner の手順 `powertoys` (order 91) が、PowerToys が入っていなければ先に入れ
  ([PowerToys を入れる](#powertoys-を入れる-winget))、Keyboard Manager と自動起動がオフならオンにして
  ([Keyboard Manager と自動起動をオンにする](#keyboard-manager-と自動起動をオンにする))、名前付きイベント
  `PowerToys_KeyboardManager_Event_Settings` を `powershell.exe` から送って読み直させる (エンジンは
  ファイルを見張っていない)。`default.json` の sha256 が前回読み直させたときと同じなら何もしない。
  Keyboard Manager がオンで PowerToys が動いていなければ、起動したときに読む
- エンジンが読むのは、同じディレクトリの `settings.json` が指す有効なプロファイル (`activeConfiguration`) の JSON。
  `settings.json` が無い (PowerToys の設定画面をまだ開いていない) ときと、プロファイルが `default` でないときは、
  送っても起動し直しても `default.json` は読まれない。91 は送る前にこれを確かめ、読まれないときは送らず記録もせずに
  案内して飛ばす (入れたばかりのマシンは[PowerToys を入れる](#powertoys-を入れる-winget))
- エディタで割り当てを変えると、次の `dotfiles apply` の手順 `files` が衝突として止まる ([衝突したら](#衝突したら))。
  取り込むときは 2 つとも取り込む

  ```powershell
  $d = "$env:LOCALAPPDATA\Microsoft\PowerToys\Keyboard Manager"
  Copy-Item "$d\default.json", "$d\editorSettings.json" $HOME\ghq\github.com\pollenjp\dotfiles\win\powertoys\keyboard-manager\
  ```

- PowerToys のエディタで同じ割り当てを手で作ってあったマシンでは、初めて配るときに 2 つとも衝突になる
  (「置いた記録が無く」と出る)。`editorSettings.json` の id (GUID) は割り当てを作るたびに振られ、
  `default.json` は `"operationType":0` (普通の割り当て) の有無が違うことがあり、同じ割り当てでも
  バイト列が揃わない。diff がこれだけ (id とその並び・`operationType`) なら、
  `dotfiles apply --steps files --force` で上書きしてよい (取り込むより、repo もほかのマシンも
  変えずに済む)

### Keyboard Manager と自動起動をオンにする

Keyboard Manager は PowerToys の既定でオフで、オフだとエンジンが起動しないので、割り当てを配っても効かない。自動起動も、
入れたばかりのマシンではオフで、サインインしても PowerToys が動かない
([ADR 041](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/041_win_powertoys_enable_km_20261105T092803JST/README.md))。91 は全体の設定
`%LOCALAPPDATA%\Microsoft\PowerToys\settings.json` の `enabled["Keyboard Manager"]` と `startup` を毎回見る。

- 両方 `true` なら何もしない (止めない・書かない)
- どちらかが `true` でなければ、PowerToys を止める → 両方を `true` にする → 起動する → 確かめる。PowerToys の本体は、
  このファイルを起動したときに読み、動いている間に書いても効かないため。PowerToys は数秒止まり、設定画面を開いていれば閉じる
- 手で Keyboard Manager か自動起動をオフにしていても、次の `dotfiles apply` でオンに戻す。動いていなくても起動する
- ほかのモジュールとほかの項目の値は変えない。ファイルが無ければ、2 つだけのファイルを作って起動する (PowerToys は無い項目を
  既定値で読み、設定画面が起動したときに全部書く)
- 止めるのはトレイのウィンドウ (`PToyTrayIconWindow`) への `WM_CLOSE` で、終わらなければ強制で止める。見るのは今のセッションの
  プロセスだけ。起動は `Start-Process` で、runner が終わっても残る。Keyboard Manager のエンジンが動くのを 30 秒まで待ち、設定を読み直し、自動起動のタスク
  (タスク スケジューラの `\PowerToys\Autorun for <ユーザー>`) があるかも見る

できないときは ⚠ を出して、後ろの手順へ進む。Keyboard Manager がオフのままなら、記録も
イベントも触らず、「読み直し済み」とも出さない。書いた後に起動や確認でつまずいたら印 (`%LOCALAPPDATA%\dotfiles\state\powertoys-enable.pending`)
を残し、次の `dotfiles apply` は両方 `true` でも起動と確認をやり直す (動いていれば起動し直さない)。

| 起きたこと | 91 がすること |
| --- | --- |
| 設定が `run_elevated: true` | 止めない・書かない (起動すると UAC の確認が出るため) |
| 止められない (今のセッションの PowerToys が管理者で動いている) | 書かない |
| `powershell.exe` が失敗する | 書かない。止める途中で切れたかもしれないので、動いていなければ起動する |
| 設定が読めない (JSON でない・空) | 止めない・書かない |
| 書けない | 元の設定のまま起動する |
| 起動できない | 設定には書いてあるので、スタートメニューから起動するよう出す |
| エンジンが動かない・起動の後にオフへ戻っている・タスクが無い | 手で確かめる手順を出す |

手でオンにするときは、PowerToys の設定画面で「入出力」→「Keyboard Manager」と、「全般」→「起動時に実行」(Run at startup) を
オンにしてから、`dotfiles apply --steps powertoys` を流し直す。

runner の手順 `powertoys` (order 91。`dotfiles apply --steps powertoys`。`--force` は変わっていなくても読み直させる) は、入っているかを clone の
`win/powertoys/Install-PowerToys.ps1 -Check` で見る。止める・起動する・待つ・イベントを送る PowerShell の本文は、Windows PowerShell に
`-EncodedCommand` で渡す。記録と印は `%LOCALAPPDATA%\dotfiles\state\`
(`powertoys-keyboard-manager.reloaded`・`powertoys-enable.pending`)。`dotfiles check` と `apply --dry-run` は全体の設定・Keyboard Manager の
`settings.json`・記録を読むだけで、PowerToys を止めない・起こさない・イベントを送らない・winget を打たない。

- SSH の会話の中 (`SSH_CONNECTION` がある) の `dotfiles apply` は、PowerToys に触らず (入れる・止める・起こす・読み直させるをせず)、確かめた結果と ⚠ を
  出す。SSH の会話 (セッション 0) からは、デスクトップの会話の PowerToys のプロセスも Keyboard Manager のイベントも見えず、止める・起こすと別の
  PowerToys を起こし、読み直させないまま記録してしまうため。PC のデスクトップの PowerShell で流す
- 管理者の PowerShell から流さない。起動し直した PowerToys も管理者で動き、次にふつうの PowerShell から止められなくなる

### FancyZones

`powertoys/fancyzones/` は PowerToys の FancyZones の設定で、どの Windows のホストにも同じものを配る。PC ごとの切り替えは
無い ([ADR 042](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/042_win_powertoys_fancyzones_20261106T100504JST/README.md)、
カスタムレイアウトの足し方は [ADR 046](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/046_win_fancyzones_layouts_by_uuid_20261109T200910JST/README.md)、
ディスプレイへのあて方は [ADR 053](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/053_win_fancyzones_layout_by_resolution_20261110T213751JST/README.md)、
横向きの既定と、全部の仮想デスクトップへの組の作り方は [ADR 054](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/054_win_fancyzones_renumber_20261113T061644JST/README.md))。
どれも manifest では配らず、runner の手順 `fancyzones` (order 92) が `dotfiles apply` のたびに書く (PowerToys の形のバイト列)。

| ファイル | 中身 | 書き方 |
| --- | --- | --- |
| `custom-layouts.json` | エディターの「カスタム」に登録したレイアウト (今は `4k-43inch` と `1080p`)。uuid・名前・座標だけ | PC の `custom-layouts.json` へ、レイアウトを uuid ごとに足す。PC にだけあるレイアウトには触らない ([カスタムレイアウト](#カスタムレイアウト)) |
| `layout-rules.json` | ディスプレイの解像度から、あてるレイアウトを決める決まり (今は 3840x2160 に `4k-43inch`、それ以外に `1080p`)。レイアウトの名前で書く | PC の `default-layouts.json` の横向きの既定を `default` にそろえ、`applied-layouts.json` のうちテンプレートのままの組を決まりのレイアウトで埋め、組の無い仮想デスクトップに組を作る。手であてたものは残す ([ディスプレイへのあて方](#ディスプレイへのあて方)) |
| `managed.json` | `settings.json` のうち dotfiles が持つキーだけを、同じ形で書いたもの。今は「Windows スナップのオーバーライド」(`fancyzones_overrideSnapHotkeys`) を `true` | そのキーだけを `settings.json` へ書く ([持つキー](#持つキー)) |

| 打つもの | すること |
| --- | --- |
| `dotfiles apply --steps fancyzones` | 持つキーの値が違えば書き、PC に無いレイアウトを足し、横向きの既定をそろえ、埋める組にレイアウトをあて、組の無い仮想デスクトップに組を作る (`dotfiles apply` でも毎回流れる) |
| `dotfiles apply --steps fancyzones --dry-run` | 判定だけ見る |
| `dotfiles apply --steps fancyzones --force` | PC のエディターで直した・消したレイアウトも repo の中身にし、手であてたカスタムレイアウト・blank の組も決まりのレイアウトにする (書き換える前のファイルは退避する。先に `--dry-run --force` で見られる) |
| `dotfiles import fancyzones <名前>… --into <worktree>` | PC のレイアウトを名前で選び、worktree の `custom-layouts.json` へ写す (繰り返せる。`--into` を省くと runner の clone に書く)。worktree を切って取り込み、PR にする ([カスタムレイアウト](#カスタムレイアウト)) |

`managed.json`・`custom-layouts.json`・`layout-rules.json` の誤りは、runner が書く前に止めて ⚠ で知らせる (CI では `win-runner` の試験が repo の
ファイルを確かめる)。ディスプレイと
仮想デスクトップは PowerShell の本文を Windows PowerShell の `-EncodedCommand` で聞く (`dotfiles check` と `apply --dry-run` も聞く。
読むだけ)。記録は `%LOCALAPPDATA%\dotfiles\state\windows-fancyzones.{applied,assigned}.json`、退避は
`%LOCALAPPDATA%\dotfiles\state\windows-fancyzones\backup\<UTC の時刻>-<pid>\` (10 回分)。

持たないもの:

| ファイル | わけ |
| --- | --- |
| `applied-layouts.json` | どのモニター × 仮想デスクトップの組にどのレイアウトをあてたか。モニターのシリアルが入り、PC ごとに違う (この repo は public)。持つのは、解像度であてるレイアウトを決める決まり (`layout-rules.json`) だけ |
| `default-layouts.json` | 組の無い画面にあてる横向き・縦向きの既定。横向きの既定だけを、runner が `layout-rules.json` の `default` にそろえる ([ディスプレイへのあて方](#ディスプレイへのあて方))。縦向きは FancyZones の既定のまま |
| `layout-hotkeys.json`・`layout-templates.json` | 今は空か既定のまま |
| `settings.json` のほかのキー | 持ちたくなったら `managed.json` に足す ([キーを足す](#fancyzones-のキーを足す)) |

#### カスタムレイアウト

repo の `custom-layouts.json` のレイアウトを、PC の `custom-layouts.json` と uuid で突き合わせ、レイアウトごとに足す。前に足した中身は
`%LOCALAPPDATA%\dotfiles\state\windows-fancyzones.applied.json` に uuid ごとに覚え、PC のエディターで直したものと見分ける (Windows Terminal の
キーごとの記録と同じ見分け方。違うのは、止めずに知らせて先へ進むところ)。

| PC 側の、そのレイアウト | すること |
| --- | --- |
| 無い (足した記録も無い) | 末尾に足す |
| repo と同じ | 何もしない (記録が無ければ記録だけする) |
| repo と違うが、前に足した中身のまま | repo が更新されたので、同じ位置で書き換える |
| repo とも前に足した中身とも違う・足す前から違う中身があった | PC のエディターで直したものとして、書き換えずに ⚠ で知らせる |
| 前に足したのに無い | PC で消したものとして、足し直さずに ⚠ で知らせる |

- **PC にだけあるレイアウト (そのマシンのエディターで作ったもの) には触らない。** 足したレイアウトをどのディスプレイにあてるかは、
  [ディスプレイへのあて方](#ディスプレイへのあて方)
- 知らせたものは ⚠ の行にする。手順は止めない。違い (diff) は、その場の出力にだけ出す。解き方:

  ```powershell
  # PC の中身を残す: worktree を切って取り込み、PR にする (名前は PC のエディターに出る名前。⚠ の文に、この手順がそのまま打てる形で出る)
  $clone = "$HOME\ghq\github.com\pollenjp\dotfiles"
  $wt = "$HOME\.herdr\worktrees\dotfiles\fancyzones-layouts"
  git -C $clone fetch origin
  git -C $clone worktree add $wt -b chore/fancyzones-layouts origin/main
  dotfiles import fancyzones 'wide-3col' --into $wt
  git -C $wt diff -- win/powertoys/fancyzones/custom-layouts.json
  git -C $wt add -A -- win/powertoys/fancyzones/custom-layouts.json
  git -C $wt commit -m 'chore: FancyZones のカスタムレイアウトを取り込む'
  git -C $wt push -u origin HEAD
  Push-Location $wt; gh pr create --fill; Pop-Location
  git -C $clone worktree remove $wt   # merge の後に片付ける (branch も消すなら git -C $clone branch -d chore/fancyzones-layouts)

  # repo の中身にする (直したものは戻し、消したものは足し直す。書き換える前のファイルは退避する)。
  # --force は、手でディスプレイにあてたカスタムレイアウト・blank の組も決まりのレイアウトで上書きするので、先に --dry-run --force で見る
  dotfiles apply --steps fancyzones --dry-run --force
  dotfiles apply --steps fancyzones --force
  ```

- PC で作ったレイアウトをほかの PC にも配るときも、上の手順で worktree に取り込んで PR にする。repo の同じ uuid は同じ位置で置き換え、無ければ
  末尾に足す。PC に同じ名前が 2 つあるとき・repo に同じ名前の別のレイアウトがあるときは、エディターで名前を変えてから取り込む。
  `custom-layouts.json` に commit していない変更があると、何も書かずに止まる。PC のファイルと記録には書かない (次の apply が、同じ中身と見て記録する)
- **runner の clone (main の checkout) には取り込まない。** `--into` を省くと runner の clone に書き、commit していない変更が clone に残って、
  `dotfiles --self-update` の pull などの邪魔になる。省いて書いたときは、runner が clone の変更を戻す行 (`git -C $clone restore -- …`) と上の手順を出す
- 取り込んだ PR には、ほかの PC の反映 (`dotfiles --self-update apply`) が要るので、PR の本文の「反映のときにすること」に書く (`CHANGELOG.md` は
  版上げの PR で書く)
- `chore/fancyzones-layouts` の branch か worktree が前の取り込みで残っていると `worktree add` が止まる。merge 済みなら上の片付けの行で消し、
  まだなら別の名前で切る
- 中身は JSON として読んだ値で比べる (キーの順・字下げ・改行・エスケープの違いは同じとみなす)。エディターは閉じるたびに 5 つのファイルを
  書き直すが、中身が同じなら、開いて閉じただけでは知らせない
- **エディターを開いたまま流さない。** エディターは閉じるときに、開いたときの中身で書き直すので、足したレイアウトが消える (次の回に
  「PC から消えています」と出るので、`--force` で足し直す)
- repo から消したレイアウトは、PC からは消さない (記録からだけ消す)
- PC に `custom-layouts.json` が無ければ、repo のレイアウトだけで作る (記録があっても。エディターはファイルを消さないので、無いのは
  PowerToys の設定を消したとき)
- 書く形は PowerToys の形 (字下げ 2・CRLF・末尾に改行なし)。隣に書いて `mv` した後に `touch` する。動いている FancyZones は `LastWriteTime` の
  変更しか見ていないので、`mv` だけでは気づかない。エディターは起動するたびに読む。書き換える前のファイルは
  `%LOCALAPPDATA%\dotfiles\state\windows-fancyzones\backup\<UTC の時刻>-<pid>\` に退避する (新しい方から 10 回分)
- repo の `custom-layouts.json` も PowerToys の形で置く (runner の試験が見る。取り込みが書き直したときの差分を、中身の変更だけにするため)。
  uuid は大文字の `{…}` で、uuid と名前は重ねない。`.gitattributes` (改行を変えない) と `.editorconfig` (CRLF・末尾に改行を足さない) で守っている
- PC のファイルを読めない (エディターが書いている途中なら、5 回まで読む)・記録が壊れている・repo のファイルに誤りがあるときは、レイアウトを
  書かずに ⚠ で知らせる。記録が壊れたら、消して流し直す (repo と違うレイアウトは、PC で直したものとして知らせる)

#### ディスプレイへのあて方

FancyZones は、レイアウトを「モニター × 仮想デスクトップ」の組ごとにあてる (PC の `applied-layouts.json`)。組の無い画面 (新しいモニター・
開いたことの無い仮想デスクトップ・番号が振り直された画面) には、横向き・縦向きの既定 (`default-layouts.json`。FancyZones の既定は priority-grid と
rows) をあてる。エディターを開いてディスプレイの数だけあてて回らずに済むよう、runner の手順 `fancyzones` が次の 3 つをする
([ADR 053](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/053_win_fancyzones_layout_by_resolution_20261110T213751JST/README.md)・
[ADR 054](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/054_win_fancyzones_renumber_20261113T061644JST/README.md))。

1. 横向きの既定を、決まりの `default` のレイアウト (今は `1080p`) にそろえる
2. テンプレートのままの組 (と、横向きの既定のままで決まりが別のレイアウトの組) を、解像度の決まりのレイアウトで埋める
3. つながっている横向きのディスプレイの組を、Windows にある全部の仮想デスクトップへ作る

決まりは `layout-rules.json` に、レイアウトの名前で書く。

```json
{
  "rules": [
    { "resolution": "3840x2160", "layout": "4k-43inch" }
  ],
  "default": "1080p"
}
```

- `resolution` は今の表示の解像度 (`幅x高さ`。物理の値で、拡大率に左右されない)。ちょうど一致したら、その `layout`。どれにも当たらなければ `default`
- `layout`・`default` は `custom-layouts.json` のレイアウトの名前 (canvas のものだけ。あてる値をエディターで確かめたのが canvas だけのため)。
  runner が確かめる
- 解像度と仮想デスクトップの一覧は `powershell.exe` で Windows に聞く (FancyZones と同じ手順で、1 回の呼び出しで両方を聞く。0.6〜0.8 秒ほど
  かかる)。`applied-layouts.json` に組があれば毎回聞く (組の無い仮想デスクトップと、ディスプレイの番号の振り直しは、Windows に聞かないと分からない)

| 組 (モニター × 仮想デスクトップ) | 既定 | `--force` |
| --- | --- | --- |
| 合うディスプレイが無い (つながっていない)・縦向き | 触らない | 触らない |
| 決まりのレイアウトがあたっている | 何もしない | 何もしない |
| テンプレートのまま (blank を除く。エディターで選んだものも) | 決まりのレイアウトにする | 同じ |
| 前に runner があてたままで、決まりか解像度が変わった | 新しい決まりのレイアウトにする | 同じ |
| 横向きの既定 (`default` のレイアウト) があたり、runner があてた記録と違う (4K の画面の新しい組が `1080p` で始まったとき) | 決まりのレイアウトにする | 同じ |
| 手であてたカスタムレイアウト (PC にだけあるものも)・blank | 残し、まとめて 1 行知らせる | 決まりのレイアウトにする |
| 組が無い (つながっている横向きのディスプレイで、その仮想デスクトップに今の番号の組が無い) | 組を作り、決まりのレイアウトにする (そのデスクトップの番号の違う古い組が手であてたものなら、そのレイアウトを写す) | 組を作り、決まりのレイアウトにする |
| 決まりのレイアウトが PC の `custom-layouts.json` に無い (PC で消した) | 飛ばして ⚠ で知らせる | `--force` が足し直してから、あてる |

- **手であてたものは、既定では残す。** blank (レイアウトなし) も、そのディスプレイではゾーンを使わないと選んだ印として残す。上書きするなら:

  ```powershell
  dotfiles apply --steps fancyzones --dry-run --force   # 何が変わるかを先に見る
  dotfiles apply --steps fancyzones --force             # 上書きする (PC で直した・消したカスタムレイアウトも repo の中身に戻る)
  ```

- runner があてた組・作った組は `%LOCALAPPDATA%\dotfiles\state\windows-fancyzones.assigned.json` に覚える (キーはモニターの ID と仮想デスクトップで、
  シリアルは入れない)。後で決まりを足したとき・ディスプレイの解像度を変えたときに、runner があてたままの組は新しい決まりへ移り、手であてた組は残る
- シリアルは見ない・読まない・出さない (FancyZones は同じ型のモニターに同じシリアルを入れるので、見分けにも使えない)。シリアルだけが違う
  古い組も、同じレイアウトにする
- 変えた組・作った組は 1 組 1 行で出す (モニター ID・解像度・仮想デスクトップの GUID の頭 8 桁・前 → 後。作った組の前は「組なし」)。書き方
  (隣に書いて `mv` → `touch`・退避・PowerToys の形) はカスタムレイアウトと同じで、FancyZones はその場で読み直す
- `powershell.exe` が無い・失敗する・60 秒たっても終わらない・`applied-layouts.json` を読めない・記録が壊れている・`layout-rules.json` に
  誤りがあるときは、書かずに ⚠ で知らせて先へ進む

**番号の振り直しと横向きの既定。** Windows は、ディスプレイの番号 (`\\.\DISPLAY1` の 1) を振り直すことがある。FancyZones の本体は番号が
変わっても、同じポート (instance) の組をそのまま使う。エディターは組を番号の一致で引くので、振り直しの後に
エディターを開くと、古い組を引けない画面に横向きの既定をあて、閉じるときにその組を先頭に書く。本体は重なった組の先頭を使うので、そこでゾーンが
変わる。

- 横向きの既定を `default` (`1080p`) にそろえておくので、そのときも `1080p` で始まる (1920x1080 の画面はそのまま正しい)。4K の画面は次の
  apply まで `1080p` のままで、次の apply が `4k-43inch` にする
- 4K の画面にエディターで手で `1080p` をあてると、横向きの既定と見分けられず、次の apply で `4k-43inch` に戻る (残したいなら `layout-rules.json`
  を変える)
- 横向きの既定に書く値は、エディターがカスタムレイアウトを既定にしたときと同じ (`zone-count`・`sensitivity-radius` は 0。FancyZones はゾーンを
  計算するときに `custom-layouts.json` から引き直す)。エディターは閉じるたびに `default-layouts.json` を書き直すので、値をそろえて書き戻しを
  繰り返さない。そろっているかは `type` と `uuid` で見る。ファイルが無ければ横向きの項目だけで作る。縦向きの既定には触らない
- 決まりの `default` のレイアウトが PC に無い (PC で消した) ときは、横向きの既定を書かずに ⚠ で知らせる (`--force` で足し直すと、その回に書く)。
  横向きの既定がすでにそのレイアウトでも、PC に無ければ「揃っています」とは言わず、既定が使えないと ⚠ で知らせる

**全部の仮想デスクトップに組を作る。** 振り直しの後にエディターを開いても、今の番号の組があればエディターはそれを引く。

- つながっている横向きのディスプレイごとに、同じ画面 (モニター ID と instance が同じ) の組の device を写し、仮想デスクトップだけを替えて、
  組の無いデスクトップへ組を作る。開いたことの無いデスクトップにも作る。シリアルは中を見ずにそのまま写す (どれが今のシリアルかを読まずに
  決められないので、シリアルの違う組はシリアルごとに作る)
- 今の番号の組がどこにも無い (番号が振り直された直後) ときは、番号の違う組から写し、番号を今のものにする。そのデスクトップにある古い組が、
  手であてたカスタムレイアウト・blank なら、作る組もそのレイアウトにし、記録しない (手であてたものとして残る。`--force` なら決まりのレイアウトにする)。
  エディターは今の番号の組を引くので、決まりのレイアウトで作ると、次にエディターを開いたときに手であてたものが消えるため
- 作った組は末尾に足す。先頭に置くと、本体が同じとみなす古い組より先に使い、手であてたレイアウトを隠しうるため。本体が `applied-layouts.json` を
  書き直すと (組の無い画面に既定をあてたときなど)、同じとみなす古い組の後ろにある組は捨てられるが、次の apply がまた作る (そのたびに書き換え、
  退避が 1 つ増える。退避は新しい方から 10 回分なので、前の退避を残したいときは別に写しておく)
- 同じ画面の組がどこにも無いディスプレイ (FancyZones がまだその画面の組を書いていない) には作らず、1 行で知らせる。
  縦向き・つながっていないディスプレイには作らない
- 仮想デスクトップを足したら、次の `dotfiles apply` (か `dotfiles apply --steps fancyzones`) でそのデスクトップの組もそろう

#### 持つキー

runner の手順 `fancyzones` は `managed.json` のキーを `settings.json` と比べ、値が違えばそのキーだけを書く。

- **設定画面で手で変えていても、次の `dotfiles apply` で dotfiles の値へ戻す。** 戻したことを 1 行出し、衝突では止めない。別の値にしたいなら
  `managed.json` を直して commit する。持つキーには、Windows Terminal と違い、記録・取り込み・退避が無い (PowerToys は `settings.json` に全部のキーを
  書くので、Terminal の判定のままだと初回に既定の `false` と衝突する。`--force` はカスタムレイアウトとディスプレイへのあて方の、取り込みは
  カスタムレイアウトのもの)
- 値が同じなら書かない (`LastWriteTime` も変えない)
- ほかのキーの値・キーの順・1 行で末尾に改行なしの形は変えない
- 隣に書いて `mv` した後に `touch` する。FancyZones は `LastWriteTime` の変更しか見ていないので、`mv` だけでは気づかない。読みかけを見せないよう、
  その場には書かない。FancyZones はその場で読み直し、PowerToys は起動し直さない
- `settings.json` が無ければ、持つキーと `name`・`version` だけのファイルを作る。FancyZones は無いキーを今の値のまま読み、設定画面は既定値で読んで、
  開いたときに全部のキーを書く (持つキーの値はそのまま)。FancyZones は `name` が無いとエラーのダイアログを出す
- `managed.json` から消したキーは、`settings.json` からは消さない。最後の値が残り、以後は戻さない
- 読めない (JSON でない)・書けないときは、⚠ を出して書かずに進む。設定画面が書いている途中に当たっても読めるよう、5 回まで読む
- FancyZones がオフ (全体の `settings.json` の `enabled.FancyZones` が `false`) のマシンでは、設定が効かないので ⚠ を出す。
  自動でオンにはしない。オンにするのは PowerToys の設定画面の「ウィンドウとレイアウト」→「FancyZones」。FancyZones は既定でオンなので、キーやファイルが無ければ警告しない。読めないときは、確かめられないと警告する
- 設定画面を開いたまま流すと、設定画面が前の値を持ったままになることがある (確かめていない)。そのまま何かを変えて前の値へ戻っても、次の `dotfiles apply` で戻す
- 効いているかは、Win + 矢印キーで窓がゾーンの間を動くかで確かめる

#### FancyZones のキーを足す

1. PowerToys の設定画面で値を決める (その場で `settings.json` に書かれる)
2. `settings.json` の `properties` の同じキーを、同じ形 (`{"value": …}`) で `managed.json` に写す。runner は直さない。object を辿った先の、object でない値 1 つが
   持つキー 1 つなので、ホットキーのように値が object のキーは、持ちたい項目だけを書いてよい
3. `dotfiles apply --steps fancyzones --dry-run` で「揃っています」と出るのを見る
4. commit して PR を出し、merge した後に `dotfiles --self-update apply`

### PowerToys を入れる (winget)

PowerToys は winget の `Microsoft.PowerToys` を user スコープ (`PowerToysUserSetup-…exe`。管理者は要らない) で入れる。
版は固定せず、winget pin も足さない。PowerToys は自分で新しい版を知らせる
([ADR 017](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/017_win_apps_winget_20261012T115007JST/README.md)、[TKT-143](https://app.notion.com/p/winget-Windows-Google-PowerToys-Google-dotfiles-3f779149a66f817a8944c9e4e460383f))。

| 打つもの | すること |
| --- | --- |
| `Install-PowerToys -Check` (PowerShell) | 入っているかを出すだけ。入っていれば終了コード 0、入っていなければ 3 |
| `Install-PowerToys` (PowerShell) | 入っていなければ入れる (`-IfMissing` を付けても同じ) |
| `dotfiles apply` (runner の手順 `powertoys`) | 先に `-Check` を流し、入っていなければ `-IfMissing` で入れる |

- 入っているかは、`PowerToys.exe` が `%LOCALAPPDATA%\PowerToys\` (user スコープ) か `C:\Program Files\PowerToys\`
  (machine スコープ) にあるかで見る。この PC は user スコープ
- 入れられなかったら (ネットワーク・winget の失敗)、⚠ で知らせ、そのまま次へ進む
  (runner は止めない)。次の `dotfiles apply` でも、もう一度入れにいく
- runner が待つ上限は、`-Check` が 60 秒、`-IfMissing` が 600 秒。時間切れになったらそう出して、そのまま次へ進む
  (どちらでも runner は止めない)
- 入れた直後に PowerToys が動いていなくても、91 が Keyboard Manager と自動起動をオンにするときに起動する
- 入れたばかりのマシンでは、PowerToys の設定画面が一度開くまで、Keyboard Manager は配った割り当てを読まない。
  エンジンが読む `settings.json` (有効なプロファイルの名前) を作るのは設定画面だけで、作っても読み直しはしないため
  ([ADR 017](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/017_win_apps_winget_20261012T115007JST/README.md) §1 の 7)。設定画面は最初の起動で開くので、
  91 は入れた直後 (止める前) と起動した直後に、`settings.json` が読めるようになるのを 30 秒まで待つ。エンジンはこのファイルが無い間に
  起動すると何も読まないので、待つときは記録を消す (`default.json` が同じでも、できた後に必ず読み直させる)。できれば読み直させ、できなければ
  記録せずに「設定画面を一度開いてから流し直す」よう案内するので、開いてから `dotfiles apply --steps powertoys`
  を流し直す。そのときに 91 が読み直させる

### Install-PowerToys.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (置き場所の候補・winget の引数・状態の表・流れ) は `powertoys/Install-PowerToys.Tests.ps1` で
  確かめる。Linux の pwsh で流すので Windows には触らない (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/powertoys/Install-PowerToys.Tests.ps1
  ```

- winget やファイルに触る部分は、実機で `-Check` を打って確かめる

## Google 日本語入力

`google-japanese-input/` は Google 日本語入力の設定とキー設定のテキストで、manifest では配らない。
Windows 側の `config1.db` は protobuf のバイナリで、保存のたびに時刻が入るので、テキストから組み立てて配る。runner の手順
`google-ime` (order 98。[runner の手順](#runner-の手順)) が配る
([ADR 015](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/015_win_google_ime_powertoys_20261011T234247JST/README.md)、
[TKT-139](https://app.notion.com/p/Windows-Google-dotfiles-win-3f679149a66f81b1a592d85d7300a62b))。

| ファイル | 中身 |
| --- | --- |
| `config.txtpb` | キー設定・ローマ字テーブルと、時刻・版・OS (`general_config`。Google 日本語入力が保存のたびに入れる) を除いた全項目 (句読点・サジェストなど)。protobuf のテキスト形式 |
| `keymap.tsv` | キー設定。キー設定の画面のエクスポートと同じ形 (MS-IME 風に F13 → IMEOn / IMEOff の行を足してある)。カスタムしていなければ置かない |
| `romaji.tsv` | ローマ字テーブル。カスタムしたときだけ置く (今は無い) |
| `dictionaries/<名前>.tsv` | 公開してよい語のユーザー辞書 (公開の辞書)。辞書ツールのエクスポートと同じ形 (「読み<TAB>単語<TAB>品詞<TAB>コメント」)。今は `Public.tsv` |

ユーザー辞書は、辞書ごとに公開の辞書と非公開の辞書に分ける (1 つの辞書の中で語ごとに分けることはしない)。公開してよい語 (顔文字など) は
この repo の `google-japanese-input/dictionaries/<名前>.tsv` に置き、ほかの語は private な `pollenjp/dotfiles-private` の
`google-japanese-input/dictionaries/<名前>.tsv` (同じ形) に置く。runner は非公開の辞書を Windows の dotfiles-private の clone
(`-Private` の bootstrap が clone し、`dotfiles --self-update` が進める) から読む。

| ホスト | 辞書の扱い |
| --- | --- |
| `pjpPrivateRepos` が on | 公開と非公開の辞書を並べて 1 つの `user_dictionary.db` に組み立て、設定と同じ判定 (下の digest・記録・衝突・`--force`) で置く。同じ名前 (大文字小文字だけが違うものも) の辞書が両方にあれば、何も置かずに止まる。dotfiles-private の clone が無ければ辞書だけ飛ばす (⚠) |
| `pjpPrivateRepos` が off | 非公開の辞書は扱わない。公開の辞書の語 (読み・単語・品詞で見る) が Windows の辞書に無ければ足すだけにする。足す先は同じ名前の辞書で、無ければその辞書を作る。消さない・書き換えない (コメントの違いも見ない) ので、手で作った辞書と語はそのまま残り、衝突の ⚠ も出ない。足したら変換サーバーを落とし、書く前の辞書は退避する (下と同じ)。check と dry-run は足す語の数だけを出す。記録 (`deployed.json`) に辞書は書かない。取り込みは辞書を書かない |

Mozc は辞書の読みのカタカナをひらがなに寄せてから使い、読み (寄せた後)・単語・品詞が同じ語を 1 つにまとめる。カタカナの読みの行を足しても
ひらがなの行と同じ語になるので、読みはひらがなの 1 行だけにする。

| 打つもの | すること |
| --- | --- |
| `dotfiles apply --steps google-ime` | 組み立てて配る (`dotfiles apply` でも毎回流れる) |
| `dotfiles check --steps google-ime` | 判定だけ見る (`apply --dry-run` も同じ) |
| `dotfiles check --steps google-ime --show-words` | 辞書の衝突でも語の diff を出す。自分の端末で打つ (Claude などのログに残る場所では流さない) |
| `dotfiles import google-ime --into <worktree>` | 画面で変えた分を、worktree の設定のテキストと辞書へ取り込む (`--into` を省くと runner の clone に書く)。辞書は名前で書く先を決める (worktree の `dictionaries/` に同じ名前の TSV がある辞書はそこへ、ほか (画面で新しく作った辞書も) は dotfiles-private へ)。worktree を切って取り込み、PR にする (下の手順) |
| `dotfiles apply --steps google-ime --force` | 衝突でも repo の中身で置き直す |

runner に `--check` は無い。runner の check と apply は、置き先がある (Google 日本語入力を使っている) PC ではテキストを組み立ててから
判定するので、テキストの誤りはその行に出る (入っていない・まだ使っていない PC と、apply で設定画面が開いている・`tasklist` で確かめられない
ときは、組み立てる前に止まる)。CI では `win/runner` の試験が repo のテキスト (公開の辞書も) を組み立てる。

- 辞書の名前は、Windows のファイル名にできるものにする (runner は `<>:"|?*`・制御文字・`CON`・`NUL`・`COM1` などの名前と、大文字小文字だけが違う
  2 つの名前を止める。画面で名前を変える)。公開の辞書の TSV も同じに確かめる。画面で辞書の名前の大文字小文字だけを変えて取り込むと、runner は
  TSV の名前を (公開の辞書なら公開の側で) 替える
- 比べるのは、時刻・版・OS (`general_config`) と辞書の id・並びを外した中身 (`pjp-google-ime digest`)。
  画面で OK を押しただけなら衝突にならない。空のコメントと空の表も「無い」と同じに扱う (単語登録
  ダイアログで足した語は、コメントが空だとコメントの項目を持たず、設定画面はカスタムしていない
  キー設定も空文字で入れるため)
- `verbose_level` が無い設定は、既定の 0 と同じに扱う (比べるときも、テキストにするときも、組み立てる
  ときも 0 で埋める)。設定画面は保存のたびに入れるが、持たない `config1.db` もあった (手で設定してあった
  マシンに初めて配ったとき、差がこれだけで衝突になった)
- 読みか単語が空の語 (辞書ツールで行を足して何も入れずに閉じると残る) は、無いものとして扱う。Mozc は
  変換に使わず、TSV にも書けないため。比べるときに外し、取り込み (`dotfiles import google-ime`) でも TSV に書かない
- 置いたら `taskkill.exe /F` で変換サーバー (`GoogleIMEJaConverter.exe`) を落とす。次のキー入力で
  起動し直し、置いた設定を読む。変換サーバーは設定を起動時にしか読まず、落とさないまま設定画面で
  OK を押すと、置いた設定が古い設定で上書きされるため
- 落とせなかったら ⚠ の行にし、落とし直しの印 (`%LOCALAPPDATA%\dotfiles\state\google-japanese-input\restart-pending`) を残す。
  次の `dotfiles apply` は、置くものが無くても印があれば落とし直し、落とせたら印を消す (check と dry-run は落とし直すと出すだけ)。
  印がある回の衝突は、古い設定が書き戻されたものかもしれない (repo 側を残すなら `--force`)
- runner は SSH の会話 (Windows のセッション 0) からもデスクトップと同じに流す。`tasklist` は全部のセッションのプロセスを数え、`taskkill` は同じ
  ユーザーの別のセッションの変換サーバーも止められる見込み (実機では確かめていない。止められなければ上の印が残り、次の apply が落とし直す)
- 直接入力モードのキー (F13 → IMEOn など) を変えたときは、アプリを起動し直すと効く
- 設定画面か辞書ツール (`GoogleIMEJaTool.exe`) が開いていると (`tasklist` で見る)、閉じるよう出して何も置かずに ⚠ にする。
  `tasklist` が無い・落ちたときも置かずに ⚠ にする
- Google 日本語入力は入っているが置き先 (`%USERPROFILE%\AppData\LocalLow\Google\Google Japanese Input`) がまだ無い
  (入れただけで一度も使っていない) ときは、一度使ってから流し直すよう出して飛ばす。置き先は Google 日本語入力が
  初めて起動したときに作るので、先に作って置くことはしない (作るときの権限と揃わないおそれがある)。新しいマシンの流れは
  [Google 日本語入力を入れる](#google-日本語入力を入れる-winget)
- 置き換える前のファイルは `%LOCALAPPDATA%\dotfiles\state\google-japanese-input\backup\<UTC の時刻>-<pid>\` に
  退避する (新しい方から 10 回分)。退避から戻すときは:
  1. 設定画面と辞書ツールを閉じる
  2. 退避したファイルを IME のディレクトリ (`%USERPROFILE%\AppData\LocalLow\Google\Google Japanese Input`) へ `Copy-Item` する
  3. `taskkill.exe /F /IM GoogleIMEJaConverter.exe` で変換サーバーを落とす (次のキー入力で起き直して読む)

  戻すと repo のテキストと違うので、次の `dotfiles apply` は衝突になる (戻した中身を残すなら `dotfiles import google-ime`)
- 画面で変えたら、次の `dotfiles apply` がこの手順 (order 98) で衝突にし、⚠ の行を出してほかの手順を流し続ける。衝突で
  出すのは、設定は diff、辞書は辞書ごとの行の数 (「Windows 側にだけある行 N・repo 側にだけある行 M」
  など) だけで、辞書の語は出力に出さない。語の diff は、自分の端末で `dotfiles check --steps google-ime --show-words`
- 取り込むときは、worktree を切って `--into` で取り込み、PR にする (runner の clone (main の checkout) に書くと、commit していない変更が残って
  `dotfiles --self-update` の pull などの邪魔になる)。設定のテキストか公開の辞書が変わったら、runner がこの手順をそのまま打てる形で出す。公開の側に
  同じ名前の TSV が無い辞書 (画面で新しく作った辞書も。うっかり公開しないため) は `--into` によらず dotfiles-private の clone に書くので、変わったら
  dotfiles-private で `git diff` を見て commit して push する (diff には辞書の語が出るので、自分の端末で見る)。新しく作った辞書を公開するなら、
  取り込んだ TSV を dotfiles-private から worktree の `win/google-japanese-input/dictionaries/` へ移して両方で commit する。
  どちらも変わらなければ「取り込みの分で commit するものはありません」と出る

  ```powershell
  $clone = "$HOME\ghq\github.com\pollenjp\dotfiles"
  $wt = "$HOME\.herdr\worktrees\dotfiles\google-ime-settings"
  git -C $clone fetch origin
  git -C $clone worktree add $wt -b chore/google-ime-settings origin/main
  dotfiles import google-ime --into $wt
  git -C $wt diff -- win/google-japanese-input
  git -C $wt add -A -- win/google-japanese-input
  git -C $wt commit -m 'chore: Google 日本語入力の設定を取り込む'
  git -C $wt push -u origin HEAD
  Push-Location $wt; gh pr create --fill; Pop-Location
  git -C $clone worktree remove $wt   # merge の後に片付ける (branch も消すなら git -C $clone branch -d chore/google-ime-settings)
  ```

  - `--into` を省くと runner の clone に書き、clone の変更を戻す行 (`git -C $clone restore -- …`。取り込みで新しくできたファイルは
    `git -C $clone clean -f -- …`) と上の手順を出す
  - `chore/google-ime-settings` の branch か worktree が前の取り込みで残っていると `worktree add` が止まる。merge 済みなら上の片付けの行で消し、
    まだなら別の名前で切る
  - 取り込みは repo のテキストを Windows 側の中身で置き換える (diff の + の行は消える)。両方を
    残すなら、テキストを手で直してから `--force`
  - repo 側 (`win/google-japanese-input/` の `config.txtpb`・`keymap.tsv`・`romaji.tsv`・`dictionaries/` と dotfiles-private の辞書) に
    commit していない変更 (未追跡のファイルも) があると、変わったファイル名を出して何も書かずに止まる。
    先に commit するか、戻してから流し直す。git の checkout か確かめられないときも止まる。同じディレクトリの
    `Install-GoogleJapaneseInput.ps1` の変更では止まらない (版を上げる途中でも取り込めるように)
  - Windows 側に `user_dictionary.db` が無ければ、辞書は取り込まない (TSV はそのまま)
- テキストは画面のエクスポートと同じ形なので、仕組みが動かないときも、GUI の「インポート」で手で戻せる

### Google 日本語入力を入れる (winget)

Google 日本語入力は winget の `Google.JapaneseIME` (machine スコープの MSI。入れる・上げるときは Windows のデスクトップに
UAC の確認が出る) で入れ、版を `win/pins.json` の `tools.google-japanese-input.version` の
1 か所で固定する。設定 (`config.txtpb`) を読み書きできると確かめた版に留めるため
([ADR 017](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/017_win_apps_winget_20261012T115007JST/README.md)、[TKT-143](https://app.notion.com/p/winget-Windows-Google-PowerToys-Google-dotfiles-3f779149a66f817a8944c9e4e460383f))。

| 打つもの | すること |
| --- | --- |
| `Install-GoogleJapaneseInput -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、差があれば 1、入っていなければ 3 |
| `Install-GoogleJapaneseInput` (PowerShell) | 揃える (入れる・上げる・pin を足す)。入れる・上げるときは UAC の確認が出る |
| `dotfiles apply` (runner の手順 `google-ime-install`。order 95) | 入っていなければ入れ (UAC の確認が出る)、差があれば ⚠ で知らせる (上げはしない) |
| `nix/scripts/check-winget-version.sh google-japanese-input` (WSL・CI) | 固定した版を winget の版の一覧と比べ、新しい版があれば知らせる ([後述](#google-日本語入力の新しい版が出たとき))。GitHub Actions の `winget-versions` は、PR で固定した版が winget にあるかだけを確かめる (`--pinned-only`) |

- 版は `GoogleIMEJaConverter.exe` の ProductVersion で読む。`C:\Program Files\` と `C:\Program Files (x86)\` の
  `Google\Google Japanese Input\` の両方を見る (版によって、入る先が違うため)
- 上げるのは runner からはしない。日本語入力は全部のアプリに読み込まれていて、入れ替えるとアプリや Windows の
  再起動が要ることがあるため。上げる前に、日本語入力を使っているアプリをできるだけ閉じる。上げた後も `-Check` が
  古い版を出すなら、Windows を再起動してからもう一度 `-Check` で確かめる
- 入れた後と上げた後に `winget pin add` で `winget upgrade --all` から外す (上げるときは先に pin を外し、上げた後に足し直す。上げる
  upgrade には `--include-pinned` も付け、外せなかったときも pin に止められない。[winget の pin](#winget-の-pin))
- 入っている版の方が新しい (Google 日本語入力が自分で上がった) ときは下げない。`-Check` と runner が ⚠ で知らせ続けるので、
  下の「版を上げる」で repo の版を追いつかせる
- 入っていなくても、固定した版が winget に無い (`-Version` の書き間違いか、winget から消えた) ときは、runner は入れにいかず
  (UAC も出さず)、repo の版 (`-Version` の既定値) の直し方を出す
- 入っている版が読めないときと、固定した版が winget に無いときは、揃えるコマンドを打っても直らないので、
  その代わりにそれぞれの直し方 (入っている版の確かめ方・repo の版の直し方) を出す
- runner が待つ上限は、`-Check` が 120 秒、入れる `-IfMissing` が 600 秒。時間切れになったらそう出して先へ進む (runner は止めない)。
  入れるときに UAC の確認を押さないまま 600 秒たった場合は、⚠ で囲んで、手で打つコマンドも出す

新しいマシンでは、98 の置き先がまだ無ければ `dotfiles apply` を 2 回流す (置き先は、Google 日本語入力が初めて起動したときにできる。
固定した版の MSI は入れる途中で作る見込みで、そのときは 1 回で済む。ADR 017 §1 の 8):

1. `dotfiles apply` を流す。UAC の確認が出たら「はい」を押す
2. 手順 `google-ime` が「まだ使われていません」と出したら、Google 日本語入力で一度何か打つ
   (入力方式が別なら切り替えてから)
3. 2 で打ったら、もう一度 `dotfiles apply` を流す。手順 `google-ime` が設定と辞書を置く

PowerToys の割り当ては、これとは別に、91 が Keyboard Manager と自動起動をオンにして PowerToys を起動し直す
([Keyboard Manager と自動起動をオンにする](#keyboard-manager-と自動起動をオンにする))。Keyboard Manager の設定 (`settings.json`) が
まだ無いと出たら、設定画面を一度開いてから 91 を流し直すと効く ([PowerToys を入れる](#powertoys-を入れる-winget))。

新しいマシンで通しては、まだ確かめていない (ADR 017 §6)。98 が衝突を出したら (初回の起動で `config1.db` ができていると、
置いた記録が無いので衝突になる)、`dotfiles import google-ime` (Windows 側を残す。[Google 日本語入力](#google-日本語入力)) か
`dotfiles apply --steps google-ime --force` (repo 側で置き直す) を選ぶ

版を上げる:

1. `win/pins.json` の `tools.google-japanese-input.version` を、`winget show --id Google.JapaneseIME --versions` にある新しい版にする
2. Windows の clone で 1 を直し、`dotfiles apply --steps files` を流して、書き換えた `pins.json` を配る
   (commit していなくても、作業ツリーのものが配られる。PowerShell の `Install-GoogleJapaneseInput` は配った方を呼ぶので、
   配るまでは古い `-Version` のまま動く)
3. この PC で `Install-GoogleJapaneseInput` を打って揃え、`dotfiles check --steps google-ime` と
   `dotfiles import google-ime` で設定を読み書きできるかを見る (取り込みは `Install-GoogleJapaneseInput.ps1` の変更では止まらない)
4. 取り込みが「今の .proto に無い項目がある」で止まったら、`nix/pkgs/pjp-google-ime/proto/` の写しを新しくする
   ([pjp-google-ime](#pjp-google-ime))
5. commit して `dotfiles apply` を流し、手順 `google-ime-install` が「揃っています」の 1 行
   (winget にもっと新しい版があれば ※ の補足も) で終わることを見る

### Google 日本語入力の新しい版が出たとき

固定した版より新しい版が winget に載って 7 日たつと、runner の `pin-updates` が知らせる
([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。手で確かめる script と見送りの一覧は
[winget の新しい版を確かめる](#winget-の新しい版を確かめる)。

- GitHub の release が無いので、出た日は、その版のディレクトリを winget-pkgs に足した commit の日から取る
  (manifest の `ReleaseDate` は版によって無い)。上流で出てから winget に載るまでは数日 (3.34.6260.0 は 3 日)
- `nix/scripts/windows-pin-updates.sh --candidates google-japanese-input` に、新しい版の manifest (winget-pkgs のディレクトリ) の URL が出る
- 比べる相手が無いので、パッケージ ID が移って winget に新しい版が来なくなっても気付けない

上げるとき: 上の「版を上げる」の 1〜5。commit を PR にすると、`winget-versions` が、書いた版が winget にあるかを確かめる

見送るとき (3・4 で設定を読み書きできないと分かったとき):

- `google-japanese-input/skipped-versions.txt` に「版 理由」を 1 行足し、`-Version` の既定値を前の版に戻して commit する
- 3 で上げたこの PC は、`Install-GoogleJapaneseInput` が下げないので、`-Check` が「入っている版の方が新しい」と
  ⚠ を出し続ける
- `-Check` の ※ の行は見送っても出続ける (winget に新しい版があるのは事実なので)

### Install-GoogleJapaneseInput.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (版の読み方・探す場所・plan・winget の引数・状態の表・流れ) は
  `google-japanese-input/Install-GoogleJapaneseInput.Tests.ps1` で確かめる。Linux の pwsh で流すので Windows には触らない
  (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/google-japanese-input/Install-GoogleJapaneseInput.Tests.ps1
  ```

- winget の引数 (`Get-WingetCommands`) の upgrade には `--include-pinned` を付け、install には付けない ([winget の pin](#winget-の-pin)。
  試験の偽の winget も、付けない upgrade を pin で止める)
- winget やファイルに触る部分は、実機で `-Check` と本番を打って確かめる

### pjp-google-ime

テキストとバイナリを行き来させる CLI (`nix/pkgs/pjp-google-ime/`。Go)。runner の `google-ime` が同じバイト列を Rust で組み立てるときの手本で、
runner の試験が突き合わせる ([runner を直すとき](#runner-を直すとき))。Windows には触らない。PATH には入れないので、使うなら dotfiles の root で
`nix run ./nix#pjp-google-ime -- <引数>`。

```sh
nix run ./nix#pjp-google-ime -- check --config-dir win/google-japanese-input     # 検証だけ
nix run ./nix#pjp-google-ime -- decode --kind config <config1.db> --out <dir>    # バイナリをテキストに戻す
nix run ./nix#pjp-google-ime -- digest --kind config <config1.db>                # 比べるための sha256
```

- Mozc の `.proto` の写しは `nix/pkgs/pjp-google-ime/proto/` にある (写した commit と、新しくする手順は
  そこの README)。新しい版の Google 日本語入力が項目を足すと、取り込み (`dotfiles import google-ime`) が止まって知らせる
- 辞書の TSV のエラーは、ファイル・行・列の数・どの列が悪いかまでを出し、読み・単語・品詞・コメントの
  中身は出さない (列がずれると品詞の列に語が入るので、品詞の値も出さない)
- テストは `nix build ./nix#checks.x86_64-linux.pjp-google-ime-unittest`

## Nerd Font

`nerd-font/Install-NerdFont.ps1` は、MesloLGM Nerd Font を、入っていなければこのユーザーに入れる。starship のプロンプトの記号 (git の
branch・言語のアイコンなど) を出すための字体で、Windows Terminal の字体 (`windows-terminal/managed.json` の `profiles.defaults.font.face`。
[Windows Terminal](#windows-terminal)) にする。starship はどのホストにも入るので、runner の手順 `nerd-font` もいつも on (minimum でも)。

| すること | 中身 |
| --- | --- |
| 取得元 | GitHub の `ryanoasis/nerd-fonts` の Release `v<固定した版>` の `Meslo.zip` (約 116 MB。Meslo の 72 の字体が入っている) |
| 確かめ | zip の SHA-256 (GitHub の Release の digest と同じ値) と、取り出す 4 つのファイルの SHA-256 を、`win/pins.json` (`tools.nerd-font`、`Get-NerdFontReleases` が読む) の値と比べ、違えば何も入れずに止まる |
| 入れるもの | `MesloLGMNerdFont-Regular.ttf`・`-Bold`・`-Italic`・`-BoldItalic` の 4 つ (family は `MesloLGM Nerd Font`)。Mono・Propo と L・S の大きさは入れない |
| 入れ方 | このユーザーの字体として入れる: `%LOCALAPPDATA%\Microsoft\Windows\Fonts\` に置き、`HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts` に「<字体の名前> (TrueType)」= <置いたパス> を書く (Windows の設定でユーザーごとに入れたときと同じ形)。管理者の権限は要らない (UAC は出ない)。入れた後、このログオンの間にも使えるように読み込ませ (`AddFontResource`)、字体が変わったと窓に知らせる。読み込ませられなければ、サインインし直すと使える |
| 入っているか | 4 つの字体の名前ごとに、このユーザーの登録 (登録が指すファイルもあること) か、すべてのユーザーの登録 (`HKLM`。`C:\Windows\Fonts` に入れたもの) で見る。版は比べない (ほかの版が入っていても入れ直さない) |

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps nerd-font` | 入っていなければ入れる。入っていれば何もしない |
| `Install-NerdFont -Check` (PowerShell) | 入っているかを出すだけ (入っていれば終了コード 0、入っていなければ 3、確かめられなければ 2) |
| `Install-NerdFont` (PowerShell) | 入っていなければ入れる (`-IfMissing` を付けても同じ) |

- 新しい版の知らせ (`pin-updates`) には載せていない (字体は上げる理由が出たときだけ上げる)。上げるときは、GitHub の API で上げる版の `Meslo.zip` の
  digest を読み (`gh api repos/ryanoasis/nerd-fonts/releases/tags/v<版> --jq '.assets[] | select(.name == "Meslo.zip") | .digest'`)、zip を落として中の
  4 つの SHA-256 を出し、表に行を足して `-Version` の既定値を変える (古い行は消してよい)。`Install-NerdFont.Tests.ps1` を流し、Windows で `Install-NerdFont` を
  打って確かめる
- 外すときは、Windows の「設定」→「個人用設定」→「フォント」で `MesloLGM Nerd Font` を選んでアンインストールする (このユーザーの字体として入っている)
- `Install-NerdFont.ps1` は副作用の無い関数 (表・URL・登録の名前・字体ごとの状態・終了コード・状態の表) と、落とす・確かめる・置くを偽物に
  差し替えた流れを `Install-NerdFont.Tests.ps1` で確かめる:

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/nerd-font/Install-NerdFont.Tests.ps1
  ```

- runner の `runner/src/steps/ensure.rs` は、終了コードと、状態の表の見出し (`MesloLGM Nerd Font (Nerd Fonts の Meslo.zip`) で分かれる。変えるときは
  向こうも直す (試験が ps1 の字と突き合わせる)

## Windows Terminal

`windows-terminal/managed.json` は、Windows Terminal の `settings.json` のうち、dotfiles が持つキーだけを書いたもの。
`manifest.toml` では配らず、runner の手順 `terminal` (order 99) が `dotfiles apply` のたびに、
そのキーだけを Store 版の `settings.json`
(`%LOCALAPPDATA%\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json`) へ書き足す
(経緯は [ADR 018](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/018_win_terminal_settings_keys_20261016T105116JST/README.md)、[TKT-167](https://app.notion.com/p/Windows-Terminal-settings-json-dotfiles-bell-3fb79149a66f81e6a695c581b5ab5cef))。

`settings.json` をファイルごと配らないのは、Windows Terminal 自身も書き換えるから (新しい WSL の distro などの
profile を見つけたとき・設定画面で保存したとき)。PC ごとに違う profile の一覧も入っている (WSL の profile の
GUID は、distro を登録したときの ID から作られる)。

| キー | 値 | 何のため |
| --- | --- | --- |
| `defaultProfile` | `{8f7d9b5a-0d26-5d3e-adf0-6567cbedf5e8}` | 新しいタブと窓を PowerShell 7 (pwsh) にする。dotfiles が fragment で置く pwsh の profile ([下](#pwsh-の-profile-fragment)) の GUID |
| `disabledProfileSources` | `["Windows.Terminal.PowershellCore"]` | Windows Terminal の pwsh の profile の生成を止める。pwsh を MSI か Microsoft Store の `Microsoft.PowerShell` で入れた PC で、生成の profile と fragment の profile が 2 つ並ばないように |
| `profiles.defaults.bellSound` | `["C:\\Windows\\Media\\Windows Information Bar.wav"]` (1 要素の配列) | BEL で鳴る音を、既定のエラー音 (SystemHand。この PC では `Windows Foreground.wav` で 2.1 秒) から 0.1 秒の短い音に替える。`bellStyle` は既定の `audible` のまま |
| `profiles.defaults.font.face` | `MesloLGM Nerd Font` | starship のプロンプトの記号を出せる字体にする。字体は runner の手順 `nerd-font` がこのユーザーに入れる ([Nerd Font](#nerd-font)) |

`defaultProfile` の初期値: Windows Terminal は `settings.json` を初めて作るとき、pwsh の profile を作れれば `defaultProfile` をそれ
(`{574e775e-4f2a-5b96-ac1e-a2962a402336}`) に、作れなければ Windows PowerShell (`{61c54bbd-c2c6-5271-96e7-009a87ff44bf}`) にする。新しい PC では
bootstrap を Windows PowerShell (Windows Terminal の中) で流すので、pwsh を入れる前に `settings.json` ができ、`defaultProfile` は Windows PowerShell になる。
これらの値は人が選んだものではないので、`windows-terminal/initial.json` (Windows Terminal が初めに書く値のうち、dotfiles が持つキーのもの) に書いておき、
`settings.json` の値がどれかと同じで記録が無ければ、衝突にせず `managed.json` の値で書き換える (`initial.json` には `managed.json` に無いキーを書けない。
runner の試験が見る)。`initial.json` は `managed.json` と同じ形の object 1 つか、その形の object の配列 (同じキーに初期値が幾つもあるとき) で書く。
`{574e775e-…}` は前に `managed.json` が持っていた値でもあり、それを書いた記録のある PC は「`managed.json` が更新された」として、記録が無い PC
(runner の記録がまだ無い・pwsh を入れてから Windows Terminal を初めて起こした) は初期値として、どちらも衝突にせず
fragment の profile へ移る。書いた後に設定画面で Windows PowerShell に戻したのは (記録があるので) 衝突になる

`bellSound` を配列で持つのは、Windows Terminal が保存するときの形に揃えるため。Windows Terminal は読むときは文字列も
配列も受けるが、`settings.json` を保存するときは、音が 1 つでも配列で書く。runner は値を形も含めて比べる (文字列と
1 要素の配列は別の値) ので、文字列で持つと、音が同じでも Windows Terminal の次の保存の後で衝突して止まる。

| 打つもの | すること |
| --- | --- |
| `dotfiles apply --steps terminal` | 書き足す (`dotfiles apply` でも毎回流れる) |
| `dotfiles apply --steps terminal --dry-run` | 判定だけ見る |
| `dotfiles import terminal --into <worktree>` | 設定画面で変えた値を、worktree の `managed.json` へ取り込む (`--into` を省くと runner の clone に書く)。worktree を切って取り込み、PR にする ([衝突したら](#windows-terminal-の設定が衝突したら)) |
| `dotfiles apply --steps terminal --force` | 衝突でも `managed.json` の値で書く |

- 書くのは `managed.json` に書いたキーだけで、ほかのキーには触らない。`profiles.defaults` に書けば全 profile に効く
- `settings.json` の値が `initial.json` の値 (Windows Terminal の初期値) で、書いた記録が無ければ、書き換える (出力は「書き換える (Windows Terminal の
  初期値)」)。取り込みは取り込まない (人が選んだ値ではないので)
- `managed.json` は `settings.json` と同じ形で書く。object を辿った先の、object でない値 1 つが、持つキー 1 つ。
  配列 (`actions`・`keybindings` など) は中を見ず、丸ごと 1 つの値として持つ
- 値は Windows Terminal が保存するときの形で書く (`bellSound` の配列など)。形が違うと、次の保存の後で衝突する
- `profiles.list` (profile の一覧) は持てない (runner が止める)。PC ごとに違うため
- 形は `jq --indent 4` の出力に揃える。取り込みが書き直したときの差分を、値の変更だけにするため (runner の試験が見る)
- Windows Terminal は `settings.json` を見張っていて、書いたらその場で読み直す
- 書く前の `settings.json` は `%LOCALAPPDATA%\dotfiles\state\windows-terminal\backup\<UTC の時刻>-<pid>\` に退避する
  (新しい方から 10 回分)。書くと字下げなどの形が `jq --indent 4` のものに変わるが、Windows Terminal は気にせず読む
- 書いた値は `%LOCALAPPDATA%\dotfiles\state\windows-terminal.applied.json` に覚える。`managed.json` から消したキーは、
  `settings.json` からは消さない (記録からだけ消す)
- `settings.json` がまだ無い (Windows Terminal を一度も起動していない) ときと、JSON として読めない (手で書いた
  コメントや末尾のカンマがある) ときは、⚠ (manual) で知らせて書かずに進む
- 見るのは Store 版だけ。Preview (`Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe`) と zip 版は見ない

### pwsh の profile (fragment)

Windows Terminal は、見つけた pwsh のうち「いちばん良い 1 つ」の profile に GUID `{574e775e-…}` と名前 `PowerShell` を振るが、pwsh を探す所は
決まっていて、bootstrap が管理者の PC で入れる 7.6 (LTS) の MSIX (package `Microsoft.PowerShell-LTS`) を見ない (見るのは、実行エイリアスの
`Microsoft.PowerShell`・`Microsoft.PowerShellPreview` の package、`%ProgramFiles%\PowerShell\*`、dotnet の global tool、scoop。Windows Terminal の
source の `PowershellCoreProfileGenerator.cpp`)。その PC では pwsh の profile が無く、`defaultProfile` が何も指さずに「既定のプロファイルが
見つかりませんでした」と出る (新しいタブは一覧の先頭の profile で、`C:\Windows\System32` で始まることがある)。

そこで pwsh の profile を、dotfiles が JSON fragment `windows-terminal/fragments/pwsh.json` で置く。`manifest.toml` で
`%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\dotfiles\pwsh.json` へ配り (runner の `files`。衝突の扱いも
ほかの配るファイルと同じ)、Windows Terminal は `settings.json` を読み直すたびに Fragments の下も読む。

- `commandline` は `pwsh.exe` (PATH で探す)。MSIX は実行エイリアス (`%LOCALAPPDATA%\Microsoft\WindowsApps\pwsh.exe`)、MSI は `%ProgramFiles%\PowerShell\7\`
  が PATH にあるので、入れ方によらず動く
- `startingDirectory` は `%USERPROFILE%`。書かないと Windows Terminal を起こした場所 (スタートメニューからなら `C:\Windows\System32`) で始まる
- 名前は `PowerShell`、アイコンは Windows Terminal が pwsh の profile に使うもの (`ms-appx:///ProfileIcons/pwsh.png`)
- GUID は fragment に書く。値は Windows Terminal が fragment の profile に GUID を書かないときに作るもの (UUIDv5 で、名前空間
  `{f65ddb7e-706b-4499-8a50-40313caf510a}` とアプリの名前 (Fragments の下のフォルダーの名前 `dotfiles`) の UTF-16LE から作った名前空間と、profile の
  名前 `PowerShell` の UTF-16LE から作る) と同じにしてある。名前を変えても GUID (`defaultProfile`) は変わらない
- pwsh を MSI か Microsoft Store の `Microsoft.PowerShell` で入れた PC では、Windows Terminal の生成の profile も作られて 2 つ並ぶので、`managed.json` の
  `disabledProfileSources` で生成を止める。fragment の `updates` で生成の profile に `hidden` を付けても、`settings.json` の一覧に Windows Terminal が書いた
  `"hidden": false` の方が勝つので隠れない。生成を止めると、`settings.json` の一覧に残る生成の profile は出なくなる (Windows Terminal が消さずに残す)
- 生成を止めるので、pwsh の Preview・scoop・dotnet の global tool の pwsh の profile も出なくなる。要るなら設定画面で profile を足す

### 音のファイルは repo に入れない

`bellSound` には、Windows に入っている音のパス (`C:\Windows\Media\…`) を書く。wav などのファイルそのものは
commit しない。この repo は public で、Windows に付いてくる音は Microsoft の著作物なので、ファイルを置くと配布に
なる。パスを書くだけなら、各 PC の Windows に入っている音をその PC で鳴らすだけで済む。

- パスのファイルが無い PC では、その音は鳴らない
- 候補は PowerShell で鳴らして聞き比べられる:

  ```powershell
  (New-Object Media.SoundPlayer "C:\Windows\Media\Windows Information Bar.wav").PlaySync()
  ```

### Windows Terminal の設定が衝突したら

`managed.json` が持つキーを設定画面で変えていた (か、既定に戻していた) と、触らずに両方の値を出して止まる。
書いた記録が無いのに違う値が先にある (初めて書くマシンで、手で設定してあった) ときも同じで、「書いた記録が無く」と
出る。その手順の行は ⚠ になり、ほかの手順は流れる。衝突しないキーは書いてある。どちらかで解く。

1. Windows 側の値を残す: worktree を切って `dotfiles import terminal --into $wt` で `managed.json` へ取り込み、PR にする (runner の clone (main の
   checkout) に書くと、commit していない変更が残って `dotfiles --self-update` の pull などの邪魔になる。⚠ の文に、この手順がそのまま打てる形で出る)。
   `managed.json` に commit していない変更があると、取り込みは何も書かずに止まる

   ```powershell
   $clone = "$HOME\ghq\github.com\pollenjp\dotfiles"
   $wt = "$HOME\.herdr\worktrees\dotfiles\windows-terminal-settings"
   git -C $clone fetch origin
   git -C $clone worktree add $wt -b chore/windows-terminal-settings origin/main
   dotfiles import terminal --into $wt
   git -C $wt diff -- win/windows-terminal/managed.json
   git -C $wt add -A -- win/windows-terminal/managed.json
   git -C $wt commit -m 'chore: Windows Terminal の設定を取り込む'
   git -C $wt push -u origin HEAD
   Push-Location $wt; gh pr create --fill; Pop-Location
   git -C $clone worktree remove $wt   # merge の後に片付ける (branch も消すなら git -C $clone branch -d chore/windows-terminal-settings)
   ```

   `--into` を省くと runner の clone に書き、clone の変更を戻す行 (`git -C $clone restore -- …`) と上の手順を出す。`chore/windows-terminal-settings` の
   branch か worktree が前の取り込みで残っていると `worktree add` が止まる (merge 済みなら上の片付けの行で消し、まだなら別の名前で切る)
2. `managed.json` の値で書く: `dotfiles apply --steps terminal --force`。元の `settings.json` は退避される

中身が同じで形だけが違う (`"…"` と `["…"]` など) ときは、Windows Terminal が保存するときの形の方を残す。Windows 側が
その形なら 1、`managed.json` がその形なら 2 で解く。逆にすると、次の保存でまた衝突する。

`settings.json` の `profiles` が配列の古い形のときは、`profiles.defaults` へ書けないので ⚠ で知らせて止まる。
設定画面で何か 1 つ変えて保存すると、Windows Terminal が object の形 (`defaults` と `list`) で書き直す。

### キーを足す

1. Windows Terminal の設定画面で値を決めて保存する (その場で効く)
2. `settings.json` の同じ場所の値を、同じ形で `managed.json` に写す。`settings.json` を手で書いた値は、Windows Terminal が
   次に保存するまで手で書いた形のままなので、設定画面で保存した後の形を写す
3. Windows Terminal が `settings.json` を初めて作るときに、そのキーに値を書くなら (`defaultProfile` のように)、その値を同じ形で
   `initial.json` に写す (新しい PC で、その値が衝突にならず書き換わる)。PC によって初期値が変わるキーは、初期値ごとに object を分けて
   配列に並べる
4. `dotfiles apply --steps terminal --dry-run` で「揃っています」と出るのを見る
   (設定画面で入れた値と同じなので、記録だけが作られる)
5. commit して PR を出し、merge した後に `dotfiles --self-update apply`

## 日付と時刻の形式

`international/managed.json` は、Windows の日付と時刻の形式 (設定の「時刻と言語」→「言語と地域」の地域設定の形式) のうち、
dotfiles が持つ値だけを書いたもの。キーはユーザーごとのレジストリ `HKCU\Control Panel\International` の値の名前。
`manifest.toml` では配らず、runner の手順 `international` (order 99) が `dotfiles apply` のたびに、`pwsh` (PowerShell の本文を
`-EncodedCommand` で渡す) で SetLocaleInfoW を呼んで書き、WM_SETTINGCHANGE (`"intl"`) を送る
([設計](https://github.com/pollenjp/dotfiles-private/blob/main/docs/superpowers/specs/2026-11-07-windows-international-format-design.md))。

| 名前 | 値 | 形式 | 出る形 |
| --- | --- | --- | --- |
| `sShortDate` | `yyyy-MM-dd` | 短い日付 | `2026-11-07` (タスクバーの時計の日付・エクスプローラーの更新日時) |
| `sTimeFormat` | `HH:mm:ss` | 長い時刻 | `09:40:05`・`14:40:05` |
| `sShortTime` | `HH:mm` | 短い時刻 | `09:40`・`14:40` (タスクバーの時計・エクスプローラーの更新日時) |

- 地域 (en-US など) そのものと、持たない値 (長い日付・通貨・小数点・週の始まりなど) は変えない
- レジストリを直には書かない。Microsoft の文書のとおり SetLocaleInfoW で書き、WM_SETTINGCHANGE を送る。開いているアプリ
  (タスクバーの時計など) はその場で読み直し、サインアウトは要らない (2026-11-07 に en-US の PC で、書いた直後にタスクバーの
  時計が `10:06 PM` / `11/7/2026` から `22:06` / `2026-11-07` になった)
- 古いアプリ向けの付随の値 (`sDate`・`iDate`・`iTime`・`iTLZero`) は、SetLocaleInfoW が形式に合わせて書き直す
  (`-`・`2`・`1`・`1`。この 3 つの形式を既定に持つ sv-SE の既定と同じ)。dotfiles では持たない
- 形式の書き方は Microsoft の文書の [日付](https://learn.microsoft.com/en-us/windows/win32/intl/day--month--year--and-era-format-pictures)・
  [時刻](https://learn.microsoft.com/en-us/windows/win32/intl/hour--minute--and-second-format-pictures) の format picture。
  形は `jq --indent 4` の出力に揃える (取り込みが書き直したときの差分を値だけにするため。runner の試験が見る)

| 打つもの | すること |
| --- | --- |
| `dotfiles apply --steps international` | 書く (`dotfiles apply` でも毎回流れる) |
| `dotfiles apply --steps international --dry-run` | 判定だけ見る (Windows の値は読む。書かず、WM_SETTINGCHANGE も送らない。`dotfiles check` も同じ) |
| `dotfiles import international --into <worktree>` | 設定画面で変えた値を、worktree の `managed.json` へ取り込む (`--into` を省くと runner の clone に書く)。worktree を切って取り込み、PR にする ([衝突したら](#日付と時刻の形式が衝突したら)) |
| `dotfiles apply --steps international --force` | 衝突でも `managed.json` の値で書く |

値ごとに、Windows の今の値を `managed.json`・前回書いた値 (`%LOCALAPPDATA%\dotfiles\state\windows-international.applied.json`)・
地域の既定と比べる。Windows Terminal の判定に「記録が無く、地域の既定のまま」の行を足したもので、初めて書くマシンでも
手で変えていなければ止まらない。

| Windows の今の値 | すること |
| --- | --- |
| `managed.json` と同じ | 何もしない (記録が無ければ記録だけする) |
| 前回書いた値と同じ | 書く (`managed.json` を変えた) |
| 記録が無く、地域の既定と同じ | 書く (初めて書くマシンで、手で変えていない) |
| それ以外 | 衝突。書かずに止まる ([衝突したら](#日付と時刻の形式が衝突したら)) |

- 書くときは、衝突でない値を全部、表の順 (`sShortDate`・`sTimeFormat`・`sShortTime`) に書き直してから読み戻して比べる。書けない・
  読み戻すと違う値は ⚠ で知らせる。記録は書けた値だけ
- グループポリシーで止められている値 (Win32 のエラー 1260) は、流し直しても書けず dotfiles では直せないので、⚠ で知らせて
  飛ばす (毎回同じ ⚠ が出る)
- `managed.json` から消した値は、Windows では戻さない (記録からだけ消す)
- `pwsh` が無い・読めないときは、⚠ で知らせて書かずに進む
- SSH の会話 (`SSH_CONNECTION`・`SSH_CLIENT` がある) の runner の apply は、書く値があれば書かずに ⚠ を出す (`apply --dry-run` はそう予告する)。Win32-OpenSSH の会話はセッション 0 で、WM_SETTINGCHANGE が
  デスクトップの会話のアプリ (タスクバーの時計など) に届かないため。PC のデスクトップの PowerShell で `dotfiles apply --steps international` を流す

### 日付と時刻の形式が衝突したら

`managed.json` が持つ値を設定画面で変えていた (か、地域を変えて新しい地域の既定に戻った) と、触らずに Windows 側・
`managed.json`・前回書いた値・地域の既定を出して止まる。書いた記録が無いのに、地域の既定とも違う値が先にある (初めて書く
マシンで、手で設定してあった) ときも同じで、「書いた記録が無く」と出る。その手順の行は ⚠ になり、ほかの手順は流れる。
衝突しない値は書いてある。どちらかで解く。

1. Windows 側の値を残す: worktree を切って `dotfiles import international --into $wt` で `managed.json` へ取り込み、PR にする (runner の clone (main の
   checkout) に書くと、commit していない変更が残って `dotfiles --self-update` の pull などの邪魔になる。⚠ の文に、この手順がそのまま打てる形で出る)。
   `managed.json` に commit していない変更があると、取り込みは何も書かずに止まる

   ```powershell
   $clone = "$HOME\ghq\github.com\pollenjp\dotfiles"
   $wt = "$HOME\.herdr\worktrees\dotfiles\international-format"
   git -C $clone fetch origin
   git -C $clone worktree add $wt -b chore/international-format origin/main
   dotfiles import international --into $wt
   git -C $wt diff -- win/international/managed.json
   git -C $wt add -A -- win/international/managed.json
   git -C $wt commit -m 'chore: Windows の日付と時刻の形式を取り込む'
   git -C $wt push -u origin HEAD
   Push-Location $wt; gh pr create --fill; Pop-Location
   git -C $clone worktree remove $wt   # merge の後に片付ける (branch も消すなら git -C $clone branch -d chore/international-format)
   ```

   `--into` を省くと runner の clone に書き、clone の変更を戻す行 (`git -C $clone restore -- …`) と上の手順を出す。`chore/international-format` の
   branch か worktree が前の取り込みで残っていると `worktree add` が止まる (merge 済みなら上の片付けの行で消し、まだなら別の名前で切る)
2. `managed.json` の値で書く: `dotfiles apply --steps international --force`

### 形式の値を足す

持てる名前は runner の表 (`runner/src/steps/international.rs` の `TABLE`) にあるものだけ (今は上の 3 つ)。長い日付 (`sLongDate`) などを持つときは:

1. `TABLE` に、名前と LCType (winnls.h の `LOCALE_*` の値) を 1 行足す。書く順も表の順
2. `managed.json` に同じ名前で値を書き、`dotfiles apply --steps international --dry-run` で判定を見る
3. commit して PR を出し、merge した後に `dotfiles --self-update apply`

## 電源とスクリーンセーバー

`power/Set-Power.ps1` は、電源とスクリーンセーバーを渡した値に揃える。runner の手順 `power` (道具の switch `windowsPower`。all で on) が、ホストの値の
`[power]` を渡して流す ([ホストの値](#ホストの値))。

| 値 (`[power]`) | 既定 (書かなければ) | 書く先 |
| --- | --- | --- |
| `monitorOffMinutes` | 120 (2 時間) | 今の電源プランの「電源につないだとき、画面を消す」(`powercfg /change monitor-timeout-ac`) |
| `sleepMinutes` | 300 (5 時間) | 「電源につないだとき、スリープ」(`powercfg /change standby-timeout-ac`) |
| `hibernateMinutes` | 0 (しない) | 「電源につないだとき、休止状態」(`powercfg /change hibernate-timeout-ac`) |
| `screenSaver` | `false` (なしにする) | `HKCU\Control Panel\Desktop` の `SCRNSAVE.EXE` を消し、`ScreenSaveActive` を `0` にする (Windows の設定で「(なし)」を選んだときと同じ)。`true` なら触らない |

- 分は 0〜10080 の整数 (0 はしない)。今の値は `powercfg /q SCHEME_CURRENT <サブグループ> <設定>` で読み、値が出なければ `/qh` (隠れた設定も出す。
  休止状態までの時間は PC によって隠れている) で読み直す (出力の言葉は表示言語で変わるので、最後の 2 つの 16 進 (AC・DC の順) だけを読む)。
  バッテリーのとき (DC) の値と、ほかの電源プランには触らない
- どちらでも読めない値は揃えにいかず (書いても読み直せないので、流すたびに落ちる)、※ の行で確かめ方と手で打つ `powercfg /change` を知らせる
- 管理者の権限は要らない (今の電源プランの値と HKCU)。組織の管理 (グループ ポリシー・MDM) で決まっている値は揃わず、揃えた後に読み直して知らせる
- スクリーンセーバーのグループ ポリシー (`HKCU\Software\Policies\Microsoft\Windows\Control Panel\Desktop`) が `ScreenSaveActive` を `0` にしていれば
  (止めている)、ユーザーの値によらず揃っている扱いにする。`SCRNSAVE.EXE` を決めているか `ScreenSaveActive` を `1` にしていれば、書かずに ※ の行で知らせる
- 戻すときは、`[power]` の値を変えて `dotfiles apply --steps power` を流すか、Windows の「設定」→「システム」→「電源」で変える (`windowsPower = false` に
  すると、runner は見なくなるだけで、書いた値は戻さない)

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps power` | ホストの値の `[power]` に揃える |
| `Set-Power -Check` (PowerShell) | 既定の値との差を出すだけ (揃っていれば終了コード 0、差があれば 1、読めなければ 2)。ホストの値を変えたなら、同じ値を `-MonitorOffMinutes`・`-SleepMinutes`・`-HibernateMinutes`・`-ScreenSaver off\|keep` で渡す |
| `Set-Power` (PowerShell) | 渡した値 (渡さなければ既定の値) に揃える |

- 試験は `power/Set-Power.Tests.ps1` (powercfg の出力の読み方 (英語・日本語)・差・終了コード・状態の表と、powercfg とレジストリを偽物にした流れ):

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/power/Set-Power.Tests.ps1
  ```

## Microsoft IME を外す

`google-japanese-input/Set-GoogleImeOnly.ps1` は、このユーザーの言語の一覧の日本語 (`ja`) の入力方式 (`InputMethodTips`) を、Google 日本語入力の 1 つだけにする
(Microsoft IME と、ほかの入力方式を外す)。runner の手順 `google-ime-only` (道具の switch `windowsGoogleImeOnly`。all で on) が、Google 日本語入力を入れる
`google-ime-install` (95)・設定を置く `google-ime` (98) の後 (99) に流す。

- Google 日本語入力の入力方式は `0411:{D5A86FD5-5308-47EA-AD16-9C4EB160EC3C}{773EB24E-CA1D-4B1B-B420-FA985BB0B80D}` (Mozc の `src/win32/base/tsf_profile.cc` の
  TSF の text service と profile の GUID)。入っているかは、その profile の登録 (`HKLM\SOFTWARE\Microsoft\CTF\TIP\{D5A86FD5-…}\LanguageProfile\0x00000411\{773EB24E-…}`)
  で見る。入っていなければ外さない (日本語を打てなくなるため。※ の行で `google-ime-install` を案内する)
- 書くのは `Set-WinUserLanguageList` で、読んだ一覧を日本語の入力方式だけ変えて書き戻す (ほかの言語・並び・日本語のほかの値は変えない)。言語の一覧の
  cmdlet は Windows PowerShell 5.1 の module なので、System32 の Windows PowerShell に打たせる。このユーザーの設定なので、管理者の権限は要らない
- 言語の一覧に日本語が無ければ何もしない (日本語を足しはしない)。開いているアプリには、開き直すまで前の入力方式が残ることがある
- Microsoft IME を戻すときは、Windows の「設定」→「時刻と言語」→「言語と地域」→ 日本語の「…」→「言語のオプション」→「キーボードの追加」で
  Microsoft IME を足す (先に `windowsGoogleImeOnly = false` にしないと、次の apply でまた外す)

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps google-ime-only` | 日本語の入力方式を Google 日本語入力だけにする |
| `Set-GoogleImeOnly -Check` (PowerShell) | 今の入力方式を出すだけ (揃っていれば終了コード 0、差があれば 1、読めなければ 2) |
| `Set-GoogleImeOnly` (PowerShell) | Google 日本語入力だけにする |

- 試験は `google-japanese-input/Set-GoogleImeOnly.Tests.ps1` (一覧の読み方・状態・書く本文 (PowerShell として読めるか) と、Windows PowerShell を偽物にした流れ):

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/google-japanese-input/Set-GoogleImeOnly.Tests.ps1
  ```

## UTF-8 の既定の文字コード

`utf8-locale/Set-Utf8Locale.ps1` は、Windows の既定の文字コード (システム ロケールの ACP・OEMCP・MACCP) を UTF-8 (65001) にする。Windows の「地域」→
「管理」→「システム ロケールの変更」の「ベータ: ワールドワイド言語サポートで Unicode UTF-8 を使用」と同じ値
(`HKLM\SYSTEM\CurrentControlSet\Control\Nls\CodePage` の `ACP`・`OEMCP`・`MACCP`)。runner の手順 `utf8-locale` (道具の switch `windowsUtf8Locale`。
all で on) が流す。

- HKLM を書くので、System32 の Windows PowerShell を UAC で昇格させ、その中で 3 つの値を書く (UAC の確認が 1 回出る。普段のアカウントが管理者でない
  PC では、管理者の資格情報を入れる。書くのは PC 全体の値なので、どのアカウントで昇格してもよい)。SSH の会話では UAC を出せないので、デスクトップの
  端末で流す
- **効くのは Windows を再起動した後。** script も runner も再起動しない。書いた後と、値は 65001 でも今動いている既定の文字コード (`GetACP`) が違うとき
  (再起動を待っている) は「再起動で効く」と出し、runner は ⚠ の行を足す
- 書く前の値を `%LOCALAPPDATA%\dotfiles\state\utf8-locale.previous.json` に残す (初めて書くときだけ。日本語の Windows の既定は ACP `932`・OEMCP `932`・
  MACCP `10001`)
- UTF-8 にすると、古いアプリ (Shift_JIS を前提にしたもの) の文字が化けることがある
- **UTF-8 にすると、Windows PowerShell 5.1 のメッセージと UI カルチャ (`Get-UICulture`) は英語 (en-US) になる。** 5.1 のコンソールのホストは、
  今のコンソールの文字コードで出せない言語を英語に替える (`SetThreadPreferredUILanguages` の `MUI_CONSOLE_FILTER`。日本語は CP932 のコンソール
  でしか出せないと見る) ので、コンソールの既定の文字コードが 65001 になると日本語を外す。画面 (エクスプローラー・設定)・PowerShell 7・日付と時刻の
  形式 (`Get-Culture`) は日本語のままで、言語の設定 (表示言語・言語の一覧) も変わらない。5.1 のメッセージを日本語で読みたい PC は
  `windowsUtf8Locale = false` にする (コンソールの文字コードを 65001 にした窓 (`chcp 65001` など) で起こした 5.1 も、同じわけで英語になる)

### UTF-8 の既定の文字コードを戻す

1. ホストの値の `[tools]` に `windowsUtf8Locale = false` を書く (書かないと、次の apply でまた UTF-8 にする)
2. 次のどちらかで戻し、Windows を再起動する
   - Windows の「設定」→「時刻と言語」→「言語と地域」→「管理用の言語の設定」→「システム ロケールの変更」で、「ベータ: ワールドワイド言語サポートで
     Unicode UTF-8 を使用」を外す
   - 管理者の PowerShell で、残した値 (`utf8-locale.previous.json`。日本語の Windows なら下の値) を書く:

     ```powershell
     $k = 'HKLM:\SYSTEM\CurrentControlSet\Control\Nls\CodePage'
     Set-ItemProperty -LiteralPath $k -Name ACP -Value '932'
     Set-ItemProperty -LiteralPath $k -Name OEMCP -Value '932'
     Set-ItemProperty -LiteralPath $k -Name MACCP -Value '10001'
     ```

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps utf8-locale` | UTF-8 にする (UAC の確認が 1 回出る。効くのは再起動の後) |
| `Set-Utf8Locale -Check` (PowerShell) | 今の値を出すだけ (揃っている・再起動を待っていれば終了コード 0、差があれば 1、読めなければ 2) |
| `Set-Utf8Locale` (PowerShell) | UTF-8 にする |

- 試験は `utf8-locale/Set-Utf8Locale.Tests.ps1` (状態・書く前の値・昇格した側の本文と、レジストリと昇格を偽物にした流れ (昇格は 1 回・UAC で断ったとき)):

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/utf8-locale/Set-Utf8Locale.Tests.ps1
  ```

## OneDrive を外す

`onedrive/Remove-OneDrive.ps1` は、OneDrive が入っていれば外す (`winget uninstall --id Microsoft.OneDrive`)。runner の手順 `onedrive-removal` (道具の switch
`windowsOneDriveRemoval`。グループ `all` のみ既定 on、`almost`・`minimum` では off。`almost`・`minimum` のホストで流すなら `[tools]` に `windowsOneDriveRemoval = true` を書く) が流す。

- 入っているかは `OneDrive.exe` の置き場所 (このユーザーの `%LOCALAPPDATA%\Microsoft\OneDrive\`・PC 全体の `Program Files\Microsoft OneDrive\`) で見る
- **リンクしていれば外さない。** アカウントをリンクしている (`HKCU\Software\Microsoft\OneDrive\Accounts` の下の `UserFolder`) か、フォルダーのバックアップ
  (デスクトップ・ドキュメント・画像を OneDrive の下へ移す。`HKCU` の `User Shell Folders` の `Desktop`・`Personal`・`My Pictures`) を使っていれば、外さずに
  ※ の行で手を出す。リンクの解除とバックアップを止めるのは OneDrive の画面の手作業 (タスクトレイの OneDrive → 設定 →「同期とバックアップ」→「バックアップを管理」で
  止め、「アカウント」→「この PC からリンクを解除」)。リンクを読めないとき (アクセスを断られたなど) も外さない
- バックアップしているかは、3 つの置き場所が OneDrive のフォルダーの下にあるかで見る。OneDrive のフォルダーは、アカウントの `UserFolder`・`HKCU\Environment` の
  `OneDrive`・`OneDriveConsumer`・`OneDriveCommercial` と、OneDrive が既定で作る `%USERPROFILE%\OneDrive`・`%USERPROFILE%\OneDrive - <組織>` (職場・学校の
  アカウント)。リンクを解除した後も移したフォルダーはそこに残るので、外さない側に倒す (置き場所を元に戻すのは、フォルダーのプロパティの「場所」タブの手作業)
- **外すのは、このユーザーに入っている OneDrive だけ** (管理者の権限は要らず、UAC の確認は出ない)。このログオンで動いている OneDrive を止めてから winget で外す
  (ほかのユーザーのセッションの OneDrive には触らない)。`%USERPROFILE%\OneDrive` の中のファイルは消さない
- PC 全体に入っていれば (`Program Files`)、外すとほかのユーザーにも効くので外さない。※ の行で、ほかのユーザーが使っていなければ Windows の「設定」→「アプリ」→
  「インストールされているアプリ」から外す (UAC の確認が出る) よう出す。残すなら、ホストの値の `[tools]` に `windowsOneDriveRemoval = false` を書く
- Windows の大きな更新で OneDrive が入り直ることがある。次の apply でまた外す (リンクしていなければ)
- 外さないときは、runner の締めの表の ⚠ の行に、どれで外さないか (リンク・バックアップしているフォルダー・PC 全体) を出す

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps onedrive-removal` | リンクしていなければ外す |
| `Remove-OneDrive -Check` (PowerShell) | 入っているか・リンクしているかを出すだけ (入っていなければ終了コード 0、入っていれば 1、リンクを読めなければ 2) |
| `Remove-OneDrive` (PowerShell) | リンクしていなければ外す |

- 試験は `onedrive/Remove-OneDrive.Tests.ps1` (置き場所 (このユーザー・PC 全体)・バックアップの見分け・状態と、winget と状態を偽物にした流れ):

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/onedrive/Remove-OneDrive.Tests.ps1
  ```

## プライバシーの設定

`privacy/Set-Privacy.ps1` は、Windows のプライバシーの設定を共有しない側 (off) に揃える。揃えるのは、新しい PC のセットアップ (OOBE) の
「デバイスのプライバシー設定の選択」で選ぶものと、その仲間のオンライン音声認識で、OOBE の画面では何を選んでもよい (`dotfiles apply` が揃える)。
runner の手順 `privacy-user` (このユーザーの値) と `privacy-machine` (PC 全体の値) が流す (道具の switch はどちらも `windowsPrivacy`。all で on)。

| 設定 | 範囲と手順 | 書く値 (Windows の「設定」のトグルが書くのと同じ場所) |
| --- | --- | --- |
| 位置情報 (位置情報サービス) | PC 全体 (`privacy-machine`) | `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location` の `Value` を `Deny` (アプリに位置情報を渡さない) |
| 位置情報 (位置情報サービスのトグル) | PC 全体 (`privacy-machine`) | 書かずに読むだけ (`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Sensor\Overrides\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}` の `SensorPermissionState`。`1` で on・`0` で off)。on なら「設定」の画面で切るよう知らせる (下の箇条書き) |
| デバイスの検索 | PC 全体 (`privacy-machine`) | `HKLM\SOFTWARE\Microsoft\MdmCommon\SettingValues` の `LocationSyncEnabled` を `0` |
| 診断データ (必須の診断データだけ) | PC 全体 (`privacy-machine`) | `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection` の `AllowTelemetry` を `1` (`0` も揃っている扱い) |
| 手書き入力とタイピングの改善 | このユーザー (`privacy-user`) | `HKCU\Software\Microsoft\Input\TIPC` の `Enabled` を `0` |
| エクスペリエンスのカスタマイズ | このユーザー (`privacy-user`) | `HKCU\Software\Microsoft\Windows\CurrentVersion\Privacy` の `TailoredExperiencesWithDiagnosticDataEnabled` を `0` |
| 広告 ID | このユーザー (`privacy-user`) | `HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo` の `Enabled` を `0` |
| オンライン音声認識 | このユーザー (`privacy-user`) | `HKCU\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy` の `HasAccepted` を `0` |

- このユーザーの値は、管理者の権限が要らない (SSH の会話でも揃う)。PC 全体の値は HKLM なので、System32 の Windows PowerShell を UAC で昇格させて書く
  (確認が 1 回出る。普段のアカウントが管理者でない PC では、管理者の資格情報を入れる)。管理者の権限で動いていれば (昇格した端末・管理者の SSH の会話)、
  昇格させずに直に書く。管理者でない SSH の会話では UAC を出せないので、PC 全体の値は揃えにいかず ※ の行で知らせる (デスクトップの端末で流す)
- 書けない値があっても、残りの値は書く (揃わなかった値は、読み直した表と終了コード 1 で分かる)
- 書くのは「設定」のトグルが書く値だけで、組織の管理の値 (グループ ポリシーの `HKLM\SOFTWARE\Policies\…`・MDM の
  `HKLM\SOFTWARE\Microsoft\PolicyManager\current\device\…`) は書かない。PC 全体の値は組織の管理の値も読む (位置情報の 2 つの値は、同じ組織の管理の値を見る):
  - 共有しない側に決まっていれば、書かずに揃っている扱い (位置情報の `DisableLocation` が `1`・MDM の `AllowLocation` が `0`・デバイスの検索の
    `AllowFindMyDevice` が `0`・診断データの `AllowTelemetry` が `0` か `1`)
  - 共有する側に決まっていれば、書かずに ⚠ と ※ の行で知らせる (位置情報の MDM の `AllowLocation` が `2`・デバイスの検索の `AllowFindMyDevice`
    (グループ ポリシーか MDM) が `1`)。書いても組織の管理が勝つので、流すたびに書きにいかない。知らせを止めるなら `windowsPrivacy = false`
  - 診断データの `AllowTelemetry` は上限で、`2`・`3` でもユーザーは「設定」の値で下げられるので、「設定」の値を書く
  - このユーザーの 4 つは、組織の管理が共有する側に決めることが無い (off に決めるか、ユーザーに任せるだけ) ので見ない
- 位置情報サービスのトグル (「設定」→「プライバシーとセキュリティ」→「位置情報」の「位置情報サービス」) は書かない。`SensorPermissionState` を `0` に
  書いてもトグルは on のままで、位置情報のサービスを起こし直すか再起動すると `1` に戻る (トグルの状態はレジストリの外にあり、サービスがそこから書き直す)。
  on なら、`-Check` と runner は ⚠ の行と ※ の手順 (「設定」で「位置情報サービス」をオフにし、確認の窓で「オフにする」を押す) で知らせ、揃えたとは
  出さない。アプリに位置情報を渡さない値 (上の `ConsentStore` の `Value`) は runner が揃える。揃えた後は、「プライバシーとセキュリティ」の
  一覧の「位置情報」の行とホームの「推奨の設定」が、トグルがオンでも「オフ」と出る (一覧ではなく、位置情報の画面のトグルを見る)
- 揃えた後にも組織の管理で揃えられないもの・画面で切るものが残れば、runner は揃えた行に加えて、※ の行を添えた ⚠ の行を出す (check・dry-run でも、
  揃える行に加えて同じ ⚠ の行を出す)。ps1 の最後の行も「揃えた」でなく「書ける値は揃えた (※ の手順ですることが残っている)」になる
- 書く前の値を `%LOCALAPPDATA%\dotfiles\state\privacy.previous.json` に残す (初めて書くときだけ。書く 7 つ全部で、値が無かったものは `null`。読むだけの位置情報サービスのトグルは残さない)
- 「設定」を開いていれば、開き直すと新しい値が出る
- アクティビティの履歴と、Start と検索のためのアプリの起動の記録は揃えない (どちらもこの PC の中に残るもので、Microsoft へは送らない)

### プライバシーの設定を戻す

1. ホストの値の `[tools]` に `windowsPrivacy = false` を書く (書かないと、次の apply でまた共有しない側に揃える)
2. Windows の「設定」→「プライバシーとセキュリティ」で、戻したいものを on にする (「位置情報」・「デバイスの検索」・「診断とフィードバック」(診断データ・
   手書き入力とタイピングの改善・エクスペリエンスのカスタマイズ)・「全般」(広告 ID)・「音声認識」。版によっては、エクスペリエンスのカスタマイズと
   広告 ID は「推奨事項とオファー」にある)。PC 全体のもの (位置情報・デバイスの検索・診断データ) は管理者の権限が要る
   - デバイスの検索は、位置情報が off の間は on にできない。位置情報を先に戻す
   - 広告 ID は「設定」で戻す (「設定」で on にすると、新しい ID を作り直す。値を直に書くと、前の ID がそのまま戻る)
3. 「設定」で戻せないときは、残した値 (`privacy.previous.json`) を書く。PC 全体の値は管理者の PowerShell で書く。下は OOBE で全部「はい」にした
   PC の値で、残した値が違えば、その値を書く:

   ```powershell
   Set-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location' -Name Value -Value 'Allow'
   Set-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\MdmCommon\SettingValues' -Name LocationSyncEnabled -Value 1
   Set-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection' -Name AllowTelemetry -Value 3
   ```

   - 残した値が `null` (前は値が無かった) のものは、書かずに値を消す (HKLM・HKCU とも。例: `Remove-ItemProperty -LiteralPath
     'HKLM:\SOFTWARE\Microsoft\MdmCommon\SettingValues' -Name LocationSyncEnabled`)
   - このユーザーの値は、普段の PowerShell で同じように書く

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps privacy-user,privacy-machine` | 共有しない側に揃える (PC 全体の値は UAC の確認が 1 回出る) |
| `Set-Privacy -Check` (PowerShell) | 今の値を出すだけ (揃っていれば終了コード 0、差があるか、組織の管理で揃えられないもの・画面で切る位置情報サービスのトグルが on なら 1、読めなければ 2)。`-Scope User`・`-Scope Machine` で片方だけ |
| `Set-Privacy` (PowerShell) | 共有しない側に揃える (`-Scope` を付けなければ両方。PC 全体の値は UAC の確認が 1 回出る) |

- 試験は `privacy/Set-Privacy.Tests.ps1` (表 (書く値の場所・組織の管理の鍵に書かない)・状態 (組織の管理)・状態の表・書く前の値・昇格した側の本文と、
  レジストリ・書き込み・昇格を偽物にした流れ (範囲・昇格は 1 回・組織の管理・管理者の権限と SSH の会話・UAC で断ったとき)):

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/privacy/Set-Privacy.Tests.ps1
  ```

## Alt+Tab のタブ表示

`alt-tab/Set-AltTab.ps1` は、Windows の Alt+Tab に Microsoft Edge のタブを表示しない設定 (ウィンドウ切り替えのみ) に揃える。
Windows の「設定」→「システム」→「マルチタスク」→「スナップまたは Alt+Tab キーを押したときにアプリのタブを表示する」で
「タブを表示しない」を選ぶのと同じ値に揃える。runner の手順 `alt-tab` はどのホストでも on (`Gate::Always`、minimum でも)。

| 設定 | 範囲と手順 | 書く値 (Windows の「設定」が書くのと同じ場所) |
| --- | --- | --- |
| Alt+Tab にアプリのタブを表示しない | このユーザー (`alt-tab`) | `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` の `MultiTaskingAltTabFilter` (DWORD) を `3` (`0`=すべてのタブ・`1`=最新の 5 個のタブ・`2`=最新の 3 個のタブ・`3`=タブを表示しない) |

- このユーザーの値 (HKCU) なので、管理者の権限は要らない (UAC の確認は出ない)
- 組織の管理 (グループ ポリシー `BrowserAltTabBlowout` / MDM が書く `HKCU\Software\Policies\Microsoft\Windows\Explorer` の `MultiTaskingAltTabFilter`)
  は書かない。値が `4` (タブを表示しない) なら書かずに揃っている扱い、`1`〜`3` など別の値なら書かずに ⚠ と ※ の行で知らせる
- 書く前の値を `%LOCALAPPDATA%\dotfiles\state\alt-tab.previous.json` に残す (初めて書くときだけ。値が無かったときは `null`)
- レジストリの書き換えは、動いているエクスプローラー (`explorer.exe`) にはすぐ効かないことがある。script も runner もエクスプローラーを
  強制終了せず、書き換えたときだけタスク マネージャーでのエクスプローラー再起動かサインアウトし直しを ※ で案内する

### Alt+Tab のタブ表示を戻す

1. Windows の「設定」→「システム」→「マルチタスク」→「スナップまたは Alt+Tab キーを押したときにアプリのタブを表示する」で
   好みの値を選ぶか、残した値 (`%LOCALAPPDATA%\dotfiles\state\alt-tab.previous.json`) を普段の PowerShell で戻す (残した値が `null` なら値を消す):

   ```powershell
   # 例: 最新の 5 個のタブ (1) に戻す
   Set-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name MultiTaskingAltTabFilter -Value 1
   # 残した値が null (前は値が無かった) のとき
   Remove-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name MultiTaskingAltTabFilter
   ```

2. `alt-tab` は `Gate::Always` なので、次に `dotfiles apply` を流すと再び `3` に揃える

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps alt-tab` | Alt+Tab に Edge のタブを表示しない設定 (`3`) に揃える |
| `Set-AltTab -Check` (PowerShell) | 今の値を出すだけ (揃っていれば終了コード 0、差があるか組織の管理で揃えられないなら 1、読めなければ 2) |
| `Set-AltTab` (PowerShell) | タブを表示しない設定 (`3`) に揃える |

- 試験は `alt-tab/Set-AltTab.Tests.ps1` (鍵と値・表示の変換・状態と終了コード (組織の管理を含む)・状態の表・締めの行と ※ の行・書く前の JSON・
  レジストリと書き込みを偽物にした流れ):

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/alt-tab/Set-AltTab.Tests.ps1
  ```

## WSL

`wsl/Install-Wsl.ps1` は、WSL と distro が入っていなければ入れる。runner の手順 `wsl` (道具の switch `windowsWsl`。all で on) が、ホストの値の
`[wsl]` (`distribution`・`name`。書かなければ `Ubuntu-24.04` を `u24` の名前で) を渡して流す。

1. WSL が入っていなければ (`%ProgramFiles%\WSL\wsl.exe` が無い)、System32 の `wsl.exe` を UAC で昇格させて `wsl --install --no-distribution` を流す
   (Virtual Machine Platform と WSL を入れる。確認が 1 回出る。SSH の会話では UAC を出せないので、デスクトップの端末で流す)。入っているかと版は
   `%ProgramFiles%\WSL\wsl.exe --version` で見て、確かめるとき (`-Check`・`dotfiles check`) は System32 の `wsl.exe` を打たない (WSL が無いと、入れるかを
   聞いてキーを待つことがある)
2. **効くのは Windows を再起動した後。** script も runner も再起動しない。入れたら印 (`%LOCALAPPDATA%\dotfiles\state\wsl-install.pending`) を置き、
   印があって再起動を待っている間 (`HKLM\…\Component Based Servicing\RebootPending`) は「再起動で効く」と出して止まり、runner は ⚠ の行を足す。
   再起動の後に `dotfiles apply` (か `--steps wsl`) をもう一度流すと、印を外して 3 へ進む (Virtual Machine Platform が初めから on の PC は、再起動を
   待たずに続けて 3 へ進む)。WSL が無いのに、ほかのわけ (Windows Update など) で再起動を待っていれば、入れずに ※ で再起動してから流し直すよう出す
3. その名前の distro が無ければ (`HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss` の `DistributionName`)、昇格せずに
   `wsl --install --distribution <distro> --name <名前> --no-launch` で入れる (このユーザーに登録する。`--name` は WSL 2.4.4 から。古ければ
   `wsl --update` を ※ で案内する)
4. **初めてのユーザーを作るのは手作業。** `wsl -d <名前>` を開くと、Linux のユーザー名とパスワードを聞かれる (対話なので runner はしない。`--no-launch` で
   入れたので、開くまで聞かれない)。WSL の中の dotfiles は、その中で [`nix/README.md`](../nix/README.md) の手順で入れる (WSL の中の `sudo` の
   NOPASSWD なども、そこで手でする)

- 前から WSL を使っている PC で、別の名前の distro しか無ければ、`[wsl] name` を使っている distro の名前にする (書かないと `u24` を足す)
- 外すときは `wsl --unregister <名前>` (distro の中のファイルは全部消える)。runner は外さない (`windowsWsl = false` にすると見なくなるだけ)

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps wsl` | 入っていなければ入れる (WSL の機能は UAC の確認が出て、効くのは再起動の後) |
| `Install-Wsl -Check` (PowerShell) | 入っているかを出すだけ (入っている・入れた後の再起動を待っていれば終了コード 0、入っていなければ 3、WSL が古い・WSL が無く、ほかのわけで再起動を待っていれば 1) |
| `Install-Wsl` (PowerShell) | 入っていなければ入れる (既定は `Ubuntu-24.04` を `u24` で。ホストの値を変えたなら `-Distribution`・`-Name` で同じ値を渡す) |

- 試験は `wsl/Install-Wsl.Tests.ps1` (名前・`wsl --version` の版の読み方 (英語・日本語)・状態 (入れた印と再起動待ち)・置き場所・引数と、wsl.exe・
  レジストリ・昇格・印を偽物にした流れ):

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/wsl/Install-Wsl.Tests.ps1
  ```

## type-clipboard

`type-clipboard/Install-TypeClipboard.ps1` は、自作の Windows のアプリ type-clipboard
([pollenjp/type-clipboard](https://github.com/pollenjp/type-clipboard)) を、GitHub の Release から固定した版で入れる。
type-clipboard はクリップボードの文字を、選んだ窓へキー入力として 1 文字ずつ打ち込む (Hyper-V の VMConnect や RDP の
サインイン画面など、貼り付けが効かない所にパスワードを入れるため)。単一の exe で、インストーラも署名も無く、winget にも無い。

- 入れるのは runner の手順 `type-clipboard` で、ホストの値の `[tools] windowsTypeClipboard = true` のマシンだけ (既定は設定グループで決まり、
  グループ all で true。minimum では入れるホストが書く)。値は dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` に書く:

  ```toml
  [tools]
  windowsTypeClipboard = true
  ```

- `Install-TypeClipboard.ps1` 自体はどの Windows のホストにも配る (manifest)。false のマシンでも、PowerShell で
  `Install-TypeClipboard` を打てば入る (runner が見ないだけ)
- 置き場所は `%LOCALAPPDATA%\Programs\type-clipboard\type-clipboard.exe`。スタートメニューの `type-clipboard`
  (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\type-clipboard.lnk`) から起こす。設定は type-clipboard が自分で
  `%APPDATA%\type-clipboard\settings.ini` に置き、dotfiles は触らない
- 版と exe の SHA-256 は `win/pins.json` の `tools.type-clipboard` (`version` は今は `0.2.1`、`releases.<版>.exe` に SHA-256) で固定する。値は Release に置いた `type-clipboard.exe.sha256` の中身と同じ
- 自作のアプリの Release なので、依存の公開からの猶予 (7 日) は置かない。猶予は第三者のパッケージの汚染版を、気付かれて
  取り下げられるまで掴まないためのもので、自分の CI が作る Release には当たらない。中身は SHA-256 で固定する

| 打つもの | すること |
| --- | --- |
| `Install-TypeClipboard -Check` (PowerShell) | 差を出すだけ (ネットワークも使わない)。揃っていれば終了コード 0、差があれば 1、入っていなければ 3 |
| `Install-TypeClipboard` (PowerShell) | 揃える (入れる・入れ替える・ショートカットを作る) |
| `dotfiles apply` (runner の手順 `type-clipboard`。order 97) | true のマシンだけ、入っていなければ入れ、差があれば ⚠ で知らせる (入れ替えはしない) |

揃えるときにすること:

1. 置き場所の exe の SHA-256 を表と突き合わせ、入っている版を決める (exe は版の情報を持たないので、表に無い SHA-256 は
   「不明」)。固定した版でなければ、固定した版の `type-clipboard.exe` を Release
   (`https://github.com/pollenjp/type-clipboard/releases/download/v<版>/type-clipboard.exe`) から置き場所の中に別の名前で落とす
2. 落とした物の SHA-256 が表の値と合うときだけ、置き場所の exe と入れ替える。合わない・落とせないときは、落とした物を消して
   何も変えずに止まる (入っている版はそのまま)。入れ替えは、PowerShell 7 では 1 回の rename (置き先が動いている exe なら何も
   変えずに落ちる)。Windows PowerShell 5.1 では古い exe を消してから名前を変えるので、その間で落ちると exe が消える (そう出る。
   打ち直せば入る)
3. スタートメニューのショートカットが無い・ほかを指していれば作り直す
4. 読み直して、版とショートカットを確かめる

- 入れ替えが要るときに置き場所の type-clipboard.exe が動いていると、何も変えずに止まって PID を出す (管理者として動いていて
  パスが読めないものも、置き場所のものかもしれないので数える)。スクリプトは type-clipboard を止めない (打っている途中かも
  しれない)。窓を閉じてから打ち直す
- 止められた実行 (runner の時間切れなど) が置き場所に残した途中の物 (`type-clipboard.exe.download-<PID>`) は、次に入れるときに
  10 分より古ければ消す
- Invoke-WebRequest で落とすので、置いた exe に Mark of the Web (`Zone.Identifier`) は付かず、起こしても SmartScreen の警告は
  出ない (中身は SHA-256 で確かめてある)
- PowerShell 7 でも Windows PowerShell 5.1 でも動く。SHA-256 は .NET で出す (PowerShell 7 から起こした 5.1 は PSModulePath を
  継ぎ、`Get-FileHash` が見つからないことがある)
- 入れるのをやめる (`windowsTypeClipboard` を false に戻す) ときも、runner は消さない。消すなら type-clipboard を閉じて、
  `%LOCALAPPDATA%\Programs\type-clipboard` とスタートメニューの `type-clipboard.lnk` を消す (設定の `%APPDATA%\type-clipboard` も
  要らなければ消す)

### type-clipboard の新しい版を出したとき

dotfiles が入れる版は自動では上がらない (runner は差を知らせるだけ)。type-clipboard の repo で新しい版の Release を出したら:

1. Release の `type-clipboard.exe` を落とし、SHA-256 を自分でも出して `type-clipboard.exe.sha256` と同じかを確かめる
   (`sha256sum type-clipboard.exe`)
2. `win/pins.json` の `tools.type-clipboard` (`releases.<版>.exe` に SHA-256。古い版の行は、
   入っている版を名前で出すために残す) と `version`・上の「今は」を新しい版にする
3. `Install-TypeClipboard.Tests.ps1` を流して PR を出す
4. merge したら、入れるマシンで `dotfiles --self-update apply` を流す (差が ⚠ で出る)。type-clipboard の窓を閉じてから、
   `Install-TypeClipboard` で揃える

### Install-TypeClipboard.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (表・版の決め方・plan・状態の表) と、落とす・ショートカット・プロセスを偽物に差し替えた流れ (SHA-256 が
  合わないと置かない・動いていると止まる・落とした物を残さない) は、`type-clipboard/Install-TypeClipboard.Tests.ps1` で確かめる。
  Linux の pwsh で流すので Windows には触らない (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/type-clipboard/Install-TypeClipboard.Tests.ps1
  ```

- 落とす・ショートカット (WScript.Shell の COM)・動いているかを見る本物の部分は、実機で置き場所を一時ディレクトリに向けて
  確かめる (本物の置き場所とスタートメニューには触らない):

  ```powershell
  $t = Join-Path $env:TEMP 'type-clipboard-try'
  & "$HOME\.config\powershell\Install-TypeClipboard.ps1" -InstallDir "$t\Programs\type-clipboard" -ShortcutDir "$t\StartMenu" -Check
  & "$HOME\.config\powershell\Install-TypeClipboard.ps1" -InstallDir "$t\Programs\type-clipboard" -ShortcutDir "$t\StartMenu"
  Remove-Item -Recurse -Force $t
  ```

## cc-pages

自作の OSS cc-pages ([pollenjp/cc-pages](https://github.com/pollenjp/cc-pages)。Claude Code の長い応答を HTML のページに書き出し、ローカルの web
ビューアで見せる。skill の `pjp-cc-page` が `cc-pages new`・`cc-pages status` を打つ) を、runner の手順 `cc-pages` が Windows に入れて常駐させる。
Linux の `nix/home/modules/cc-pages.nix` (systemd の user service と config.toml) と `nix/scripts/bootstrap-cc-pages.sh` (clone して go build) に
当たる。Windows では go も mise も使わず、cc-pages の CI が作った Release の exe を置く。決めたことと経緯は dotfiles-private の
`docs/superpowers/specs/2026-12-09-win-cc-pages-design.md`。

- 入れるのは道具の switch `windowsCcPages` のホストだけ (all で on、minimum では off。Linux の `dotfiles.ccPages.enable` と同じ)。待ち受けの port は
  ホストの値の `[ccPages] port` (Linux の `dotfiles.ccPages.port`。書かなければ cc-pages の既定の 7777)。値は dotfiles-private の
  `win/hosts/<ユーザー>@<PC>.toml` (か手元の `host.toml`) に書く:

  ```toml
  [tools]
  windowsCcPages = true

  [ccPages]
  port = 7778        # 7777 がほかと重なる PC だけ (WSL の cc-pages を wslrelay が Windows の localhost に出している、など)
  ```

| 置くもの | 場所 | 中身 |
| --- | --- | --- |
| exe | `%LOCALAPPDATA%\dotfiles\bin\cc-pages.exe` | 固定した版の Release の zip の `cc-pages.exe`。置き場はユーザーの PATH の末尾に足す (pjp・agent-selector と同じ置き場) |
| config.toml | `%USERPROFILE%\.config\cc-pages\config.toml` | `addr = "127.0.0.1:<port>"` (`[ccPages] port` を書いたホストだけ。Linux の home-manager と同じ中身。serve も `cc-pages new` も読む) |
| task | タスク スケジューラの root の `cc-pages-serve-<ユーザーの SID>` | `conhost.exe --headless "<exe>" serve`。trigger は今のユーザーのログオンと、置いた時刻から 1 分ごと (期限なし)。2 つ目を起こさない (IgnoreNew)・時間の上限なし・電池でも起こして止めない・隠す・優先度 5 (通常)・Interactive・Limited |
| 記録 | `%LOCALAPPDATA%\dotfiles\state\cc-pages.json` | 置いた版・CPU・zip と exe の SHA-256・置いた config.toml の SHA-256 |

- ページの置き場は cc-pages の既定の `%USERPROFILE%\.local\share\cc-pages` (dotfiles は触らない)
- 窓は出さない。task が起こすのは `conhost.exe --headless` で、cc-pages の窓 (コンソール) を作らない。serve が落ちても、次の 1 分の trigger が
  起こし直す (動いている間の trigger は IgnoreNew で何もしない。Task Scheduler の「失敗したら起こし直す」は 0 でない終わり方では効かない。0.6.0 までの
  op-reason の中継の task と同じ形)
- 再起動の後も、ログオンで起きる (hc の端末は再起動で戻らないので、端末で起こさない)

### 版の固定

- 版は `win/pins.json` の `tools.cc-pages` (`version` は頭に v を付けない。Release の tag は `v<版>`、`releases.<版>` に CPU ごとの zip の SHA-256 (`amd64`・`arm64`。Release に置いた `cc-pages-windows-<arch>.zip.sha256` の頭の 64 字と同じ)) で固定する。runner は動くときに clone から読む (runner の exe には埋めないので、版を上げても runner の key は変わらない)
- `version` を null にすると (cc-pages の Windows の Release を出す前の形)、手順 `cc-pages` は「版をまだ固定していない」の · を出すだけで、何も
  落とさず・起こさない (終了コードに数えない)
- 自作の OSS の Release なので、type-clipboard・op-reason と同じく依存の公開からの猶予 (7 日) は置かず、中身を SHA-256 で固定する。固定した版より
  新しい版の知らせ (`pin-updates`) にも入れない (cc-pages の Release を出したら、その流れで上げる)

### 揃えるときにすること

1. 記録と bin の exe を比べる (固定した版・CPU・zip を置いた exe のままなら何もしない。check はネットワークに出ない)
2. 違えば (無い・版が違う・手で替えた)、この PC の CPU (`PROCESSOR_ARCHITEW6432`、無ければ `PROCESSOR_ARCHITECTURE`。amd64・arm64 だけ) の zip を
   `https://github.com/pollenjp/cc-pages/releases/download/v<版>/cc-pages-windows-<arch>.zip` から落とし、SHA-256 が `win/pins.json` の値と合うときだけ
   解く。zip の直下の `cc-pages.exe` の `--version` が固定した版を名乗るのを確かめてから bin に置く (動いている exe は退けてから置く。退けたものは
   serve を止めた後か、次に置くときに消す)。落とした物は成否によらず消す
3. config.toml を、`[ccPages] port` を書いたホストは書き、書かないホストは置かない (前にこの手順が置いたものは消す)。置いた記録の無い中身・置いた後で
   変わった中身は衝突として触らない (`dotfiles apply --steps cc-pages --force` で `config.toml.dotfiles-bak-<日時>` に退避して上書き・消す)
4. task を置く (形が違えば置き直す。無効にしてあれば有効に戻す)
5. `http://127.0.0.1:<port>/` が cc-pages の一覧を返すかと、port で待ち受けている process が置き場の exe の serve かを見る。exe・config.toml・task を
   替えた・置き場の exe を書いたより前に作られた serve (前の exe の serve) が動いている・動いているのに答えないときは、置き場の exe の
   `cc-pages.exe serve` の process を止めてから (`Stop-ScheduledTask` は conhost しか止めず、serve が port を持ったまま残りうる)、task を起こし、
   答えるまで 30 秒待つ
   - cc-pages の serve は、待ち受ける前に `%USERPROFILE%\.claude\projects` の会話の記録を全部読む (記録が大きいと時間がかかる)。作られて 5 分の
     うちの serve は起動中とみなして止めず (締めの行は「起動中」の ·)、起こした serve が 30 秒のうちに答えなくても、動いていれば · にする
     (少し後で `dotfiles check --steps cc-pages`)
   - config.toml が衝突している間は、待ち受ける port が決まらないので serve に触らない

- 版を固定していない・この CPU の SHA-256 が無い・Release が無い (HTTP 404) ときは · で知らせて続ける (Linux の「取れなければ警告して続ける」)。前に
  置いた exe があれば、その exe で task と serve を揃える
- 落とせない (github.com に届かない)・SHA-256 や版が合わない・exe を起こせない ときは ⚠ (置いてある exe はそのまま)。`cc-pages.exe` は署名が無いので、
  Smart App Control がオンの PC では止められる (runner の exe と同じ。オフにする)
- port を別のもの (cc-pages でないもの・HTTP で答えないもの・ssh の LocalForward、WSL の cc-pages を Windows の localhost に出す wslrelay など。
  cc-pages が答えても、待ち受けている process が置き場の exe の serve でなければ別のもの) が持っていれば、serve を起こさずに ⚠ で直し方
  (`[ccPages] port`) を出す
- check と dry-run は何も書かず・落とさず・起こさない (task と serve の様子は PowerShell で読む)

### cc-pages の様子を確かめる

| 打つもの (Windows の PowerShell) | 見るもの |
| --- | --- |
| `dotfiles check --steps cc-pages` | 締めの行の exe・config.toml・PATH・task・serve (揃っていれば ✔) |
| `cc-pages --version` (新しい PowerShell で) | 固定した版 |
| `Get-ScheduledTask -TaskName 'cc-pages-serve-*' \| Get-ScheduledTaskInfo` | `LastTaskResult` (10 進で出る)。267009 (`0x00041301`) は serve が動いている、2147946720 (`0x800710E0`) は動いているので 1 分ごとの起動を退けた (失敗ではない)。ほかの値のままなら起こせていない |
| ブラウザで `http://localhost:<port>/` | cc-pages の一覧 (port を書かなければ `http://localhost:7777/`) |
| `Get-NetTCPConnection -LocalPort <port> -State Listen` | port の持ち主 (`OwningProcess`)。serve が起きないときに、ほかのものが持っていないかを見る |

- serve が答えないときは、手で起こすと誤りが出る: `& "$env:LOCALAPPDATA\dotfiles\bin\cc-pages.exe" serve` (port の衝突・config.toml の誤りなど。
  Ctrl+C で止める)

### status line と footer

- status line の 📄top (cc-pages の会話のトップページへのリンク) は、`cc-pages` が PATH にあるときに出る。PATH は新しい端末から効くので、初めて入れた後は
  herdr-app を上げ直す (動いている Claude Code の status line には出ない)
- 📄top と footer の cc-page の規則の port は、同じ `[ccPages] port` から埋める (`claude-statusline`・`agy-settings` が statusLine の command に
  `--cc-pages-port <port>` を足し、`claude-footer-links` が規則の port を替える。書かなければ 7777 のまま)。`windowsCcPages` によらない (Linux と同じ)
- port を替えると、前の port で作ったページのリンク (`http://localhost:<前の port>/…`) は開けなくなる (ページは残るので、リンクの port を今の値に
  書き換えれば開ける。Linux と同じ)
- footer から溢れたリンクを会話のトップページに残す Stop の hook (`footer-links-archive`) は、Windows にはまだ入れない ([Claude Code の設定](#claude-code-の設定))

### 止める・やめる

- いったん止める: task を無効にしてから serve の process を止める (無効にしないと、1 分のうちに起き直る)。次の `dotfiles apply` は task を有効に戻して
  起こす:

  ```powershell
  Get-ScheduledTask -TaskName 'cc-pages-serve-*' | Disable-ScheduledTask
  Get-CimInstance Win32_Process -Filter "Name = 'cc-pages.exe'" | Where-Object CommandLine -match '\sserve' | ForEach-Object { Stop-Process -Id $_.ProcessId }
  ```

- やめる: `windowsCcPages` を false にしても、runner は exe・config.toml・task を消さない (type-clipboard などと同じ)。上の手で止めてから
  `Get-ScheduledTask -TaskName 'cc-pages-serve-*' | Unregister-ScheduledTask -Confirm:$false` で task を消し、`%LOCALAPPDATA%\dotfiles\bin\cc-pages.exe`・
  `%USERPROFILE%\.config\cc-pages\config.toml`・`%LOCALAPPDATA%\dotfiles\state\cc-pages.json` を消す (ページの `%USERPROFILE%\.local\share\cc-pages` は
  要らなければ消す)

### cc-pages の新しい版を出したとき

dotfiles が入れる版は自動では上がらない。cc-pages の repo で Windows の Release (`v<版>`) を出したら:

1. Release の `cc-pages-windows-amd64.zip`・`cc-pages-windows-arm64.zip` と、それぞれの `.sha256` を落とし、SHA-256 を自分でも出して `.sha256` と同じかを
   確かめる (`gh release download v<版> -R pollenjp/cc-pages -p 'cc-pages-windows-*'` → `sha256sum -c cc-pages-windows-amd64.zip.sha256 cc-pages-windows-arm64.zip.sha256`)
2. `win/pins.json` の `tools.cc-pages` (`version` (頭に v を付けない) と `releases.<版>` の `amd64`・`arm64`) を書き換える
3. `win/runner` で `cargo test cc_pages` (repo の `win/pins.json` が読めるかも見る) を流して PR を出す
4. merge したら、入れる PC で `dotfiles --self-update apply` を流す (新しい exe を置き、動いている serve を止めて起こし直す)

## op-reason

`op-reason/Install-OpReason.ps1` は、Windows の op-reason (自作の OSS ([pollenjp/op-reason](https://github.com/pollenjp/op-reason))。
1Password CLI の wrapper) を、GitHub の Release から固定した版で入れる。WSL の op
([`nix/README.md`「WSL の op を理由つきで呼ぶ (1Password CLI)」](../nix/README.md#wsl-の-op-を理由つきで呼ぶ-1password-cli)) は、
呼び出しごとに Windows の `op-reason.exe` (動かないときは隣の `launcher.ps1`) を起こして承認の窓を出す。v0.11.0 から既定の導入方式は
**Per-User x64 MSI インストーラー** (`op-reason-windows.msi`・管理者権限・UAC 不要) で、Smart App Control (SAC) 向けの
`op-reason-windows.zip` フォールバック (`-Method zip`) も維持する。どちらの中身も完全 1:1 の
`op-reason.exe`・`launcher.ps1`・`powershell-entry\`・`SKILL.md`・README・ライセンスで、WSL の実行ファイルと同じ版にそろえる
(呼び出しの取り決め (payload の版) が変わった版どうしでは断られる。0.1.0 から 0.13.0 まで同じ取り決め)。

- 入れて揃えるのは Windows 側の runner の手順 `op-reason` ([runner の手順](#runner-の手順)。clone の `Install-OpReason.ps1` を呼ぶ)。on/off は
  ホストの値の `[tools] onePassword` (WSL の記録 `op-reason.json` は読まない)。runner を使わない Windows では、op-reason の README の「Windows で」の
  手順で手で入れる (置き場所を下の既定にすれば、WSL の op の既定の `OPREASON_EXE` のまま使える)
- 置き場所は `%LOCALAPPDATA%\Programs\op-reason`。MSI は既定で `ADDLOCAL=Core,PathExe,StartMenuShortcut` を導入し、このフォルダーを
  **ユーザーの `PATH` 末尾に自動追加**し、スタートメニューに `op-reason.lnk` (`op-reason.exe --settings`) を置き、「インストールされているアプリ」にも
  登録する。新しく開く Windows 端末から `op-reason` をそのまま呼べる (WSL の `PATH` にも反映する場合は `wsl --shutdown`。ただし WSL の `op` は
  `home/modules/op-reason.nix` が設定する `OPREASON_EXE` (`/mnt/c/Users/<windowsUserName>/AppData/Local/Programs/op-reason/op-reason.exe`) で直接見つけ、
  `launcher.ps1` はその隣から探すため、再起動前でも動作する)
- 版と MSI の SHA-256 (`msi`)・zip の SHA-256 (`zip`)・中身の値 (`tree`) は `win/pins.json` の `tools.op-reason` (`version` は今は `0.13.0`、`releases.<版>`) で固定する。`msi` と `zip` はそれぞれ Release に置いた `.sha256`
  の中身と同じ。WSL の実行ファイルの版 (`nix/pkgs/op-reason/default.nix` の `version`) と同じにする (テストが突き合わせる)
- 自作のアプリの Release なので、type-clipboard と同じく依存の公開からの猶予 (7 日) は置かない。中身は SHA-256 で固定する
- WSL の実行ファイルは switch で上がるので、Windows の部品も `dotfiles apply` のたびに揃える (type-clipboard と違い、版や導入方式がずれていれば
  入れ替え・自動移行までする)。`op-reason.exe` は op の呼び出しの間しか動かない
- 0.4.0 からの `op-reason.exe` は SSH の中継 (`op-reason.exe --ssh-agent`。1Password の SSH agent の前に立ち、鍵を使うたびに呼び手と
  理由を窓に出す) にもなる。中継を使うホスト (ホストの値の `opReasonSshRelay` が on) では、runner が
  op-reason 自身の task (0.7.0 から。op-reason の CLI で揃える) で中継を常に動かし、Windows と WSL の ssh を中継へ向ける。そのホストでは
  上の「op の呼び出しの間しか動かない」が崩れるので、入れ替えや移行のときは中継を止めて入れ替え、起こし直す ([SSH の中継](#ssh-の中継))。中継を使わないホストでは、
  dotfiles は中継を起こさず、ssh をそこへ向けもしない (WSL の側の入口 `op-reason-ssh` は名前を PATH に置くだけ)
- **Smart App Control (SAC) への対処**: `op-reason.exe` と `op-reason-windows.msi` には署名が無い。
  - MSI 自体は動くが `op-reason.exe` が SAC に止められる環境: ホストの `[opReason]` に `powershellEntry = true` を書く (または
    `Install-OpReason -PowerShellEntry`) と、MSI が `PathPowerShellEntry` Feature を有効にして `<置き場所>\powershell-entry` を
    ユーザーの `PATH` 先頭へ追加する。WSL からの呼び出しはひとりでに `launcher.ps1` に回る (毎回の試しをやめるなら `OPREASON_RUNNER=launcher`)
  - 未署名 MSI 自体が SAC に止められる環境 (`msiexec` が 1625 等で失敗): ホストの `[opReason]` に `installMethod = "zip"` を書く (または
    `Install-OpReason -Method zip`) と、従来の `op-reason-windows.zip` 展開方式へフォールバックする。zip 方式では `PATH` を自動で変えないため、
    Windows から直に呼ぶときは `<置き場所>\powershell-entry` (および `<置き場所>`) を必要に応じて `PATH` に足す
  - `Install-OpReason.ps1` は、中継を使わないホスト (`-SshRelay` を渡さないか `off` で、中継の task が無い) では `op-reason.exe` を起こさないので、
    `op-reason.exe` が止められても入れて揃えられる (中継を使うホストでは `op-reason.exe --settings` を打つ。中継そのものが exe を動かすので、
    止められるホストでは中継を使えない)

| 打つもの | すること |
| --- | --- |
| `Install-OpReason -Check` (PowerShell) | 差を出すだけ (ネットワークも使わない)。揃っていれば終了コード 0、版ズレ・Feature ズレ・zip→MSI 自動移行が要れば 1、入っていなければ 3 (`-SshRelay` で中継を確かめられなければ 2) |
| `Install-OpReason` (PowerShell) | 既定の MSI で揃える (新規導入・既存 zip からの自動移行・MSI アップグレード) |
| `Install-OpReason -PowerShellEntry` (PowerShell) | MSI に `PathPowerShellEntry` Feature を含めて揃える (SAC で `op-reason.exe` が止められる環境向け) |
| `Install-OpReason -Method zip` (PowerShell) | zip 展開方式で揃える (SAC で未署名 MSI が止められる環境向け。既に MSI が入っていれば先にアンインストールする) |
| `Install-OpReason [-Check] -SshRelay per-call\|show-only\|off` (PowerShell) | SSH の中継も揃える (モードなら op-reason の CLI で op-reason 自身の task と中継を揃え、`off` なら残った task を消す。0.6.0 までの task は 1 回だけ移す。[SSH の中継](#ssh-の中継))。`-SshRelay` を渡さなければ task を置きも消しもしない |
| `dotfiles check --steps op-reason` (PowerShell。runner) | `-Check` だけを流し、締めの表に揃っている・入っていない (apply で入れる)・揃っていない (apply で揃える) を出す (何も変えない) |
| `dotfiles apply --steps op-reason` (PowerShell。runner) | 導入・移行・入れ替えする (`dotfiles apply` でも毎回流れる。order 90) (揃えられなければ締めの表の ⚠ に直し方を出す)。`-SshRelay` にホストの値の中継のモードか `off`、非既定時のみ `-Method zip`・`-PowerShellEntry` を渡す |

揃えるときにすること (既定 MSI):

1. 置き場所の中身の値 (`Tree`) と MSI の登録を読み、入っている版・導入方式 (msi / zip)・Feature の状態を判定する (`op-reason.exe --version` は聞かない)。
   登録は Windows Installer の API (COM の `WindowsInstaller.Installer` の `RelatedProducts`) で、op-reason の MSI の UpgradeCode
   (`{7B94B729-8D4C-469E-A8F6-71A79E160354}`) から ProductCode と版を引く (msiexec と同じ登録を見る。COM を使えないときだけ、HKCU・HKLM の
   `Uninstall` と今のユーザーの `Installer\UserData\<SID>\Products\*\InstallProperties` を探す)。置き場所と Feature の状態は MSI が書く
   `HKCU\Software\pollenjp\op-reason` から読む。per-user の MSI の登録は `HKCU\…\Uninstall` に出るとは限らず、前はそこだけを読んでいたので、
   MSI で入れた後も「zip」と読んで毎回の apply が移行をやり直し、同じ ProductCode の `/i` が 1603 で落ちていた
2. 導入・移行・入れ替えが必要なら、Release (`https://github.com/pollenjp/op-reason/releases/download/v<版>/op-reason-windows.msi`) から置き場所の
   隣 (`op-reason.download-<PID>.msi`) に落とし、SHA-256 が表の `Msi` と合うときだけ次へ進む (合わなければ落とした物を消して何も変えずに止まる)
3. 管理下の SSH 中継が動いていれば安全に止める (承認ダイアログ表示中や管理外の `op-reason.exe` が動いていれば止めずに中断)
4. 置き場所に中身があれば (zip 環境からの自動移行も、MSI 版の入れ替えも)、旧ディレクトリを隣 (`op-reason.old-<PID>`) にバックアップ退避する。
   登録済みの MSI が新しい MSI の MajorUpgrade で上がれないとき (登録の版が固定した版と同じ・新しい・読めない、または別の置き場所の登録) は、
   先に `msiexec /x <ProductCode> /qn /norestart /l*v <ログ>` で外す (外すのは、ふつう Windows Installer の手元の控えで済み、入れたときの MSI は
   要らない。登録がもう無い 1605 は外せたとみなす。控えが無くて 1612 で落ちたら、登録の版の MSI を導入元に置いて外し直す。
   [控えも導入元も無い登録を外す](#控えも導入元も無い登録を外す))。同じ版の MSI は同じ ProductCode なので、`/i` は入れ直し (再構成) になり、
   入れたときの MSI (消した一時ファイル) を探して 1603 で落ちるため、同じ版の Feature を変えるときも外してから入れる
5. `msiexec /i <msi> /qn /norestart INSTALLFOLDER="<置き場所>" ADDLOCAL=Core,PathExe,StartMenuShortcut /l*v <ログ>` (`-PowerShellEntry` 時は
   `PathPowerShellEntry` を追加) でサイレント導入し、配置後のディレクトリが表の `Tree` と一致するかを確かめる。
   `/x`・`/i` が落ちたり中身が合わなかったりしたら、入れかけた MSI の登録 (前からあって外していない登録 (MajorUpgrade の前の版) と違うもの) を
   `/x` で外し、退避していた旧ディレクトリを元通りに復元 (ロールバック) し、ログの場所と SAC フォールバック
   (`Install-OpReason -Method zip` / `[opReason] installMethod = "zip"`) を案内して止める。入れかけた登録を外せなければ、登録が残ったことと
   外すコマンドを出す (登録だけが残って置き場所の中身と食い違わないように)
6. 成功したらバックアップ・落とした MSI・ログを消し、止めた SSH 中継を起こし直してから状態を読み直して確かめる

- 入れ替えや移行が要るときに置き場所の `op-reason.exe` が動いている (op の呼び出しの途中) と、何も変えずに止まって PID を出す (管理者
  として動いていてパスが読めないものも数える)。呼び出しが終わってから打ち直す。スクリプトは止めない (承認を待っている途中かも
  しれない)。動いているのが SSH の中継の task の中継だけなら、lock を取れたときだけ止めて入れ替え、起こし直す ([SSH の中継](#ssh-の中継))
- 止められた実行 (runner の時間切れなど) が隣に残した途中の物 (`op-reason.download-*`・`op-reason.new-*`・`op-reason.old-*`・`op-reason.msi-*`) は、
  次に入れるときに 10 分より古ければ消す。今の登録の導入元の MSI (入れたときの MSI。途中の物と同じ形の名前) だけは消さない
  ([控えも導入元も無い登録を外す](#控えも導入元も無い登録を外す))
- Invoke-WebRequest で落とすので、展開した物に Mark of the Web (`Zone.Identifier`) は付かない。`powershell-entry` の `.ps1` も
  `Unblock-File` せずに RemoteSigned で動く (中身は SHA-256 で確かめてある)
- 記録などの置き場 (`%LOCALAPPDATA%\op-reason`。記録の `log.jsonl`・窓で選んだ言語の `settings.json`・0.3.0 からは窓のリンクに使う
  アカウントの ID の `account.json`・0.4.0 からは中継の記録の `ssh-log.jsonl` など) は op-reason が置く別の場所で、触らない
- PowerShell 7 でも Windows PowerShell 5.1 でも動く。SHA-256 と展開は .NET で行う (PowerShell 7 から起こした 5.1 は PSModulePath を
  継ぎ、`Get-FileHash`・`Expand-Archive` が見つからないことがある)
- 入れるのをやめる (WSL の op を入れないマシンにする) ときも、runner は消さない。MSI で入れたものを消すなら Windows の
  **設定 → アプリ → インストールされているアプリ → op-reason → アンインストール** でファイル・`PATH`・ショートカットをまとめて外せる
  (zip で入れた場合は op の呼び出しが無いときに `%LOCALAPPDATA%\Programs\op-reason` を消す。記録の `%LOCALAPPDATA%\op-reason` も要らなければ消す)
- 設計の経緯とロールバック・SAC フォールバックの細部は dotfiles-private の ADR 148 (`docs/adr/148_op_reason_msi_installer_*`)

### 控えも導入元も無い登録を外す

MSI の登録を外す (`msiexec /x`) のに使う MSI は、ふつう Windows Installer が手元に持つ控え (`C:\Windows\Installer\<…>.msi`) で、入れたときの
MSI は要らない。控えが外からの働き (セキュリティソフトなど) で消えると、Windows Installer は登録の導入元 (入れたときの MSI のあった
フォルダーと、その名前) を探す。`Install-OpReason.ps1` は入れたときの MSI (`op-reason.download-<PID>.msi`) を導入の後に消すので、そこにも無く、
`msiexec /x` は 1612 (導入元が見つからない) で何も変えずに終わる。置き場所の `op-reason.exe` も一緒に消えていると、登録を外せないので
入れ直しにも進めず、何度 `dotfiles apply` を流しても同じ所で止まる。そこで、次のように外す:

- `msiexec /x <ProductCode>` が 1612 を返したら、登録の版の MSI を Release から落として SHA-256 が表の `Msi` と合うことを確かめ (登録の版が
  固定した版と同じなら、入れるために落とした MSI を使う)、導入元の場所 (入れたときのフォルダーの下の、入れたときの名前。たとえば
  `%LOCALAPPDATA%\Programs\op-reason.download-<前の PID>.msi`) に写してから、同じ `msiexec /x <ProductCode>` を打ち直す。Windows Installer は
  導入元の一覧を最後に使った導入元から探し、見つけた MSI の PackageCode を登録と照らして使う。置いた MSI は、外せても外せなくても消す
- 導入元の場所に置けない (フォルダーがもう無い (作らない)・同じ名前のものがある (上書きしない)・書けない・登録の事実を読めない)、
  または置いてもまた 1612 になる (Windows Installer の探す場所が、読めた導入元と違う) ときは、置き場所の隣のフォルダー
  (`op-reason.msi-<PID>-source`) に入れたときの名前 (読めなければ `op-reason-windows.msi`) で置き、`msiexec /x "<その MSI>"` で外す。
  このときの 1605 (渡した MSI の製品は入っていない) は、外せたとみなさない (登録の製品は別の MSI のもので、残っている)
- 登録の版が固定した版より古く、新しい MSI の MajorUpgrade で上がる道も、控えも導入元も無ければ先に同じ形で外す (MajorUpgrade は中で前の版を
  外すので、外せずに落ちる)。控えの有る無しは、Windows Installer の API (COM の `ProductInfo` の `LocalPackage`) が返すパスの実体で見る
  (パスを読めなければ、今までどおり MajorUpgrade に任せる)。入れたときの MSI が導入元に残っていれば、Windows Installer が自分で
  見つけるので、今までどおり進める。その MSI (残っていたもの・手で置いたもの) は、古くても途中の物の掃除で消さない
- zip 方式へ切り替えるとき (`-Method zip`) の `msiexec /x` も同じ形で外す (zip 方式は MSI を落とさないので、登録の版の MSI を別に落とす)
- 控えも導入元も無いと分かっている登録の版が固定した版と違う (か zip 方式の) ときは、その版の MSI を、SSH の中継を止める前・置き場所に
  触る前に落としておく。そこで用意できない (登録の版の MSI が表に無い (表より新しい版・読めない版)・落とせない・SHA-256 が合わない) なら、
  何も変えずに止まる。置いても外せない (登録が Release の MSI のものでない) ときは、置き場所を前の中身に戻して止まる。どちらも、手で直す手を
  1 行で出す (入れたときと同じ MSI を、出たパス (導入元の場所) に置いてから打ち直す)。署名の無い MSI は、SHA-256 が表と合うものしか
  `msiexec` に渡さない
- `-Check` は、入れ替えるときに外す登録の控えも導入元も無ければ、※ の行で知らせる (その版の MSI が表に無ければ、外せないことと手で置く
  場所も出す)。置き場所の中身が表のどの版とも合わず、`op-reason.exe` が無ければ、「入っている版」の行に「op-reason.exe が無い」と書く
- 文書で確かめた範囲と実機でしか確かめられない範囲・検討した案は dotfiles-private の ADR 179 (`docs/adr/179_op_reason_msi_source_absent_*`)

### op-reason の手引き (skill)

op-reason の手引き (AI エージェント向けの skill。理由の書き方・拒否と時間切れのあとにすること。`op-reason --skill` と同じ中身) を、
Windows のエージェントが自分で見つける skill の置き場に置く。置かないと、Windows のエージェントは op-reason を知らずに素の `op.exe` を
打ち、理由の窓の無い 1Password の承認だけが出る。

| 手順 | 置き先 | 効く条件 |
| --- | --- | --- |
| `op-reason-skill` | `%USERPROFILE%\.claude\skills\op-reason\SKILL.md` (claude-<名前> のアカウントの `~/.claude-<名前>\skills\` へは `claude-accounts` が写す) | `onePassword` と `windowsClaudeCode` |
| `agy-op-reason-skill` | `%USERPROFILE%\.gemini\config\skills\op-reason\SKILL.md` | `onePassword` と `windowsAgy` |
| `codex-op-reason-skill` | `%USERPROFILE%\.codex\skills\op-reason\SKILL.md` | `onePassword` と `windowsCodex` |

- 写す元は、手順 `op-reason` が入れた置き場所の `SKILL.md` (`%LOCALAPPDATA%\Programs\op-reason\SKILL.md`。MSI と zip のどちらの中身にもあり、
  `Install-OpReason.ps1` が中身の値で確かめる)。`op-reason.exe` を起こさないので、Smart App Control が exe を止めるホストでも置ける
- 置いた `SKILL.md` は dotfiles が持つ生成物で、違えば書き直す (手で直した写しも。衝突として残さない)。op-reason の版を上げると写す元が
  替わり、`dotfiles check` が違いを出し、`dotfiles apply` が写し直す。写す元が無ければ (op-reason が入っていない) ⚠ で知らせ、何も書かない
- op-reason 自身の設定 `skill.windows`・`skill.folder.<folder>` (`op-reason --settings`) は off のままにする (on にすると、同じ置き先を
  op-reason と runner の 2 か所から書く)
- `onePassword` を off にしても、置いた `SKILL.md` は消さない (要らなければ手で消す)
- 素の `op.exe` を打たせない決まりは、dotfiles の skill `pjp-secrets` の「マシンの違い」の Windows の行と、その `references/windows.md`
  (PowerShell でテンプレートを渡す形) にも書く

### SSH の中継

0.4.0 からの `op-reason.exe` は SSH の中継 (`op-reason.exe --ssh-agent`) にもなる。1Password の SSH agent (`\\.\pipe\openssh-ssh-agent`)
の前に立ち、鍵を使う呼び出しごとに、呼び手と理由を op-reason の窓に出す (op-reason の README の「SSH keys: the relay」)。dotfiles は、
switch を on にしたホストでだけ、runner が中継を op-reason 自身の task (logon と 1 分ごと) で起こし、Windows と WSL の ssh を中継へ向ける
(dotfiles-private の ADR 089・ADR 098)。

- per-call (既定) では、鍵を使ってよいかを決めるのが 1Password の画面から op-reason の窓に移る。1Password は中継 (op-reason) を
  1 回承認するだけになり、呼び出しごとの許可は op-reason の窓が受け持つ。show-only では決めるのは 1Password の画面のままで、
  op-reason の窓は誰が・何のためにを並べるだけ (1Password を「リクエストごと」にする人向け)
- 中継が動いていなければ、Windows と WSL の ssh は鍵を使えない (黙って 1Password に直に回らない)

#### 入れ方

switch は 2 つ。どちらも既定は off で、同じ PC で両方を on にする (片方だけだと、WSL の ssh だけが中継に向く・中継を通らないのに
窓の知らせが出るなど食い違う)。

| 側 | 書く所 (dotfiles-private) | 効くもの |
| --- | --- | --- |
| Windows | `win/hosts/<user>@<pc>.toml` の `[tools]` に `opReasonSshRelay = true` (`onePassword = true` も要る)。モードは `[opReason] sshRelayMode` (`per-call`・`show-only`。書かなければ per-call) | runner の手順 `op-reason` が op-reason の CLI で op-reason 自身の task を作って中継を起こし、手順 `ssh-config` が中継を指す `IdentityAgent` のファイルを置く |
| WSL | `nix/hosts/<user>@<hostname>.nix` の `modules` に `{ dotfiles.opReason.sshRelay.enable = true; }` (モードは `.mode`。Windows と同じ値にする) | WSL の `ssh` の wrapper が `op-reason-ssh` を起こす・Claude の hook (ssh-agent-notice) の知らせ ([`nix/README.md`「SSH の中継を使う」](../nix/README.md#ssh-の中継を使う)) |

- Windows の側を揃えるのは runner の `dotfiles apply` だけ (WSL の setup は中継に触らない)
- dotfiles の変更が main に入ってから dotfiles-private で on にする (先に on にすると、runner は知らないキーで、setup は評価で止まる)。
  当てるのは Windows の `dotfiles apply` (task・中継・`IdentityAgent`) が先で、WSL の `setup --update` (wrapper) が後

#### op-reason の task

0.7.0 から、中継の task は op-reason 自身が持つ (root のフォルダの `\op-reason-ssh-relay-<SID>`。`<SID>` はユーザーの SID)。
`Install-OpReason.ps1 -SshRelay <モード>` は task を自分で置かず、op-reason の CLI で比べて揃える (dotfiles-private の ADR 098。op-reason の
設計の §18)。runner は switch が on ならモード、off なら `off` をいつも渡す (手で打つ `Install-OpReason` は渡さない。
渡さなければ task を作りも消しもしない)。

- モード: `op-reason.exe --settings check relay.autostart=on relay.mode=<モード> relay.running=on --json` で比べ (0 同じ・1 違う・2 読めない)、
  違えば同じ値の `set` で揃える。op-reason が task を作り、`settings.json` に `relay.mode` を書き、中継を起こして答えるのを 15 秒待つ。中継の
  モードは task の引数でなく `settings.json` から読む (task の動作は `op-reason.exe --ssh-agent --task <名前>`)。モードを替えると op-reason が
  中継を起こし直す。止めた中継 (`relay stop` で task が無効) も起こす
- `off`: op-reason の task があれば `set relay.autostart=off` (op-reason が中継を止めて task を消す)。どちらの task も無ければ `op-reason.exe`
  を起こさない (中継を使わないホストで Smart App Control に当たらないように。task の有る無しは `Get-ScheduledTask` で読む)
- task の形 (logon と 1 分ごとの trigger・2 つ目を起こさない・隠す・優先度 5・失敗したら起こし直す設定は無い) は op-reason が決める
  (op-reason の README の「起こし方」)。0.6.0 までの dotfiles の task と同じ形
- 確かめられない (`check` が 2・`op-reason.exe` を起こせない・JSON を読めない) ときは、`-Check` も揃える流れも終了コード 2 で何も変えない
- `--settings` は 0.7.0 からの `op-reason.exe` にだけ渡す (入れ替えが要れば、入れ替えた後の exe で打つ)。`-SshRelay` は 0.7.0 より前の
  `-Version` には渡せない
- 置き場所が既定 (`%LOCALAPPDATA%\Programs\op-reason`) でなければ、`-SshRelay` を渡しても task にも中継にも触らない (一時の置き場所で
  試すときに、本物の task をその置き場所の exe に向けない。op-reason の `set` は打った exe を task の動作にする)

#### 前の task からの移し (1 回だけ)

0.6.0 までの dotfiles は task `\pjp\op-reason-ssh-relay` を自分で置いていた。`-SshRelay` を渡されてそれが残っていれば、op-reason の設計の
§18 の順で 1 回だけ移す:

1. 前の task の中継を、op-reason の lock を取ってから止める (task を無効にし、0.7.0 の中継には stop event で止まるよう頼み、残っていれば
   `Stop-ScheduledTask`)。lock を取れなければ (窓が開いている) 何も変えずに止まる。前の task が一瞬だけ動いて見えても、答えている中継が
   op-reason の task のものなら止めない (どの中継かは op-reason に聞く)。ほかで起こした中継が答えていれば、lock を取ってから前の task だけを止める
2. 入れ替えが要れば入れ替え、lock を放して `set relay.autostart=on …` (op-reason が自分の task を作って中継を起こす)
3. `set` が通ったら前の task を消す。通らなくても op-reason の task ができていれば消し (task を 2 つ残さない)、できていなければ前の task を
   有効に戻して中継を起こし直す (次の apply がまた移す)

逆の順 (前の中継が動いている間に `set`) だと、op-reason は自分の task を無効で作る。`-SshRelay off` なら 1 の後に前の task を消すだけ。
入れ替えが落ちたときは、前の task を有効に戻して中継を起こし直す (0.6.0 の exe では op-reason の task を作れない)。

#### 版上げ

- 置き場所を入れ替えるときに、動いている `op-reason.exe` が中継だけなら、止めて入れ替え、起こし直す。どの中継かは op-reason に聞く
  (`op-reason.exe --settings get relay.running --json` の `ours`・`by`。0.6.0 の exe なら `--ssh-agent --status` と前の task の様子)
  - op-reason の task の中継: 入れ替える前に `op-reason.exe --settings relay stop` (op-reason が task を無効にし、lock を取って止める)、
    入れ替えた後に新しい exe で `set …` (モードのとき) か `relay start` (`-SshRelay` なし)。何も動いていなくても op-reason の task が有効
    なら止めておく (1 分ごとの trigger が入れ替えの途中に古い exe を起こさないように)。ただし、ほかで起こした中継が答えていれば `relay stop` を
    打たない (持ち主の違う中継には、op-reason の task を無効にしてから断る)。`relay stop` で止めていた中継 (task が無効) は、`-SshRelay` なしでは
    起こさない
  - 前の task の中継: lock を取ってから task を無効にして止め、入れ替えてから、移す (`-SshRelay` つき) か、有効に戻して起こし直す (なし)
- lock を取れない・`relay stop` が断る (中継が窓を開いている・1Password の確認を待っている)・ほかの `op-reason.exe` (op の呼び出し・task の
  外で起こした中継) も動いているときは、今までどおり何も変えずに止まる。答えてから `dotfiles apply` を打ち直す
- 入れ替えが落ちて前の中身に戻したら、止めた中継を前の exe で起こし直す
- op-reason の task がある間は、0.7.0 より前の版に入れ替えない (その版は task の動作の `--task` を知らない)。下げるなら先に
  `op-reason.exe --settings set relay.autostart=off`
- 起こし直した中継の最初の署名では、1Password の承認がもう一度要る (下の「1Password の承認」)

#### IdentityAgent のファイル

- runner の手順 `ssh-config` が `%USERPROFILE%\.ssh\config.d\00-op-reason-ssh-relay.ssh_config` に `IdentityAgent \\\\.\pipe\op-reason-ssh-agent`
  (OpenSSH は設定の `\\` を 1 つの `\` と読むので、頭の 2 つを重ねる) を書く。名前の頭の `00-` で `config.d` の最初に読まれ、接続先ごとの
  `IdentityAgent` より先に効く。`config` は変えない ([ssh の設定](#ssh-の設定))
- 置く前に中継が `--status` に答えるかを見る。初めてで答えなければ置かずに ⚠ (ssh は今までどおり 1Password に直に行く)。前に置いた
  ものがあれば消さずに ⚠ (鍵は使えない)。`op-reason.exe` が無いのも答えないとみなす
- dotfiles-private の `ssh/` には同じ名前のファイルを置かない (置くと、中継のファイルを置かずに ⚠)
- dotfiles-private の `ssh/` が空・読めないときは、ほかのファイルと同じく中継のファイルも置かず消さない。switch が on なのに無い・off なのに
  残っているときは ⚠ を出す (off なのに残ると、中継が止まったときに鍵を使えない)

#### 確かめ方

| 打つもの (Windows の PowerShell) | 見るもの |
| --- | --- |
| `Install-OpReason -Check -SshRelay per-call` | 版と中継の行 (task・前の task・`relay.autostart`・`relay.mode`・`relay.running`)。揃っていれば終了コード 0、確かめられなければ 2 |
| `& "$env:LOCALAPPDATA\Programs\op-reason\op-reason.exe" --settings list` | op-reason の設定の全部 (中継の task・答えている中継とその持ち主・ほかに中継を起こす task) |
| `& "$env:LOCALAPPDATA\Programs\op-reason\op-reason.exe" --ssh-agent --status` | 中継が答えれば `(pid N)` と終了コード 0 |
| `Get-ScheduledTask -TaskName 'op-reason-ssh-relay*'` | op-reason の task (`\` の `op-reason-ssh-relay-<SID>`) の有る無しと状態 (`Running`)。前の task (`\pjp\`) が残っていないこと |
| `dotfiles check --steps op-reason,ssh-config` | runner の判定 (中継だけが違えば「SSH の中継が揃っていない」、確かめられなければ ⚠ の「確かめられなかった (終了コード 2)」) |

#### 中継が止まったとき

- 鍵は使えない (ssh が失敗する)。op-reason の task が 1 分のうちに起こし直す。中継を止めた (通知領域の鍵のアイコンの「止める」・
  `relay stop`) ときは task が無効になっているので起き直らない。`op-reason --settings relay start` (WSL でも打てる。Windows では置き場所の
  `op-reason.exe`) で起こす (答えるかは `op-reason.exe --ssh-agent --status`)
- task の最後の結果 (`Get-ScheduledTaskInfo -TaskPath '\' -TaskName "op-reason-ssh-relay-<SID>"` の `LastTaskResult`。10 進で出る) は、
  中継が動いている間は `0x800710E0` (2147946720。1 分ごとの起動を、動いている中継があるので「新しいインスタンスを開始しない」で
  退けた。「要求を拒否した」と読めるが失敗ではない) か `0x00041301` (267009。task が起こした中継が動いている)。中継が終わった直後は、
  ほかの値 (中継の終了コード) のことがある (task の動作が終わると、その終了コードが入る見込み。次の 1 分ごとの起動で中継が起き直れば
  `0x00041301` に戻る)。1 分を過ぎてもほかの値のままなら、task が中継を起こせていない (Smart App Control など。`Install-OpReason` の
  「SSH の中継が答えない」の案内が見るのもこの値)
- 1 回だけ 1Password に直につなぐ: `ssh -o 'IdentityAgent=\\\\.\pipe\openssh-ssh-agent' <接続先>` (WSL でも PowerShell でも `\` を
  4 つ。`-o` は設定より先に効く)
- 手で中継を起こして試すときは、先に `op-reason --settings relay stop` で止める (task も無効になる。終わったら `relay start` で戻す)。中継は 1 つのログオンに 1 つで、task の外で中継が動いていると、1 分ごとの trigger が
  毎分 `op-reason.exe` を起こしては「もう動いている」で終わらせる

#### 1Password の承認

- 1Password が承認するのは中継の process (画面の名前も op-reason)。要るのは、中継が起き直った後 (logon・版上げ・落ちた後の 1 分ごとの
  trigger) と、1Password をロックした後の最初の署名。その後は、ロックするか中継が起き直るまで 1Password の画面は出ない
- 1Password は、求めの出どころのアプリか窓が前面にないと画面を伏せ、アイコンに点を付ける
  ([1Password の文書](https://www.1password.dev/ssh/agent/authorization))。op-reason は 0.6.0 から、許可を押すと 1Password が答えるまで
  中継の窓を前に出すので、1Password の画面はすぐ出る。それでも出なければ、
  タスクバーの 1Password のアイコンから「SSHリクエストを待機中……」(英語の表示では "SSH request waiting") を開いて、約 60 秒のうちに
  承認する (過ぎると 1Password が依頼を閉じ、ssh は断られる)
- 1Password の画面の「すべてのアプリケーションで承認」には印を付けない (付けると、中継を通らずに 1Password に直につなぐ道 (上の 1 回
  だけの書き方など) も、ロックするまで黙って通る)

#### 毎日の見え方

- WSL の ssh・git push・pf のたびに、op-reason の窓で許可を押す。端末で打った ssh の仲間のコマンドは「この端末を 60 分」も選べる
- herdr-app の example-laptop へのつなぎは、herdr-app を起こしたときと、許可から 60 分たってつなぎ直すときに窓が出る。example-laptop から転送された
  署名 (agent の転送) は 1 つずつ窓が出る
- Claude の git は gh の HTTPS なので、窓は出ない。Claude Code・Codex・agy が打つ ssh には、op-reason の SSH の理由の hook が理由
  (`OPREASON_SSH_REASON`) を付ける (説明を理由にする・ssh が見えるコマンドは理由を付けるまで止める。[op-reason の SSH の理由の hook](#op-reason-の-ssh-の理由の-hook))。
  WSL の Claude には hook (ssh-agent-notice) も知らせる

#### やめ方

2 つの switch を外す (ホストの値の `opReasonSshRelay` と、WSL の `dotfiles.opReason.sshRelay.enable`)。Windows で `dotfiles apply` を
流すと op-reason の task を消し (`set relay.autostart=off`。op-reason が中継を止める)、`IdentityAgent` のファイルを消す。WSL で `setup --update` を流すと、wrapper が `ssh.exe` に戻る。

#### 中継を通らないもの

commit の署名 (`op-ssh-sign-wsl.exe`。1Password と直に話す)・`ssh-add` (鍵の一覧。`ssh-add.exe` のまま)・Git for Windows の同梱の ssh
(MSYS2)・WSL の Linux の ssh (`USE_LINUX_SSH=1`)・`scp`・`sftp` (WSL では `/usr/bin/ssh` を起こす)。

Git for Windows の同梱の ssh は、中継にも 1Password の pipe にも届かない (MSYS2 の ssh は Windows の named pipe の agent を使えない)。Windows の
git は、`git-config` の手順が書く `core.sshCommand` で Windows の OpenSSH の ssh を使うので、中継を通る ([git の設定](#git-の設定))。

### op-reason の SSH の理由の hook

op-reason (0.10.0 から) の hook `op-reason.exe --hook claude|codex|agy` を、SSH の中継を使うホスト (ホストの値の `[tools] opReasonSshRelay`。
`onePassword` も要る) の Windows の Claude Code・Codex・agy に登録する。エージェントがシェルのコマンド (Claude Code の PowerShell・Bash の
tool、Codex のシェル、agy の `run_command`) を打つ前に動き、理由の無いコマンドの頭に tool の説明を理由として付け (`$env:OPREASON_SSH_REASON = '<説明>'; …`。
Codex は説明の欄が無いので付けない)、ssh が見えるコマンドに理由が無ければ止め、`hc exec` に `--env` で理由を渡す。理由が見えるのは
中継の窓だけなので、ほかのホストには登録せず、前に登録したものは外す。WSL の側 (`nix/README.md`「SSH の呼び出しに理由を付けるフック」) と
同じ決まり (dotfiles-private の ADR 147)。

| 手順 | 置くもの |
| --- | --- |
| `claude-hook` | `%USERPROFILE%\.claude\settings.json` の `PreToolUse` の matcher `Bash\|PowerShell` に exec form の `{"type": "command", "command": "<%LOCALAPPDATA%\Programs\op-reason\op-reason.exe>", "args": ["--hook", "claude"], "timeout": 10, "onFailure": "continue"}`。op-reason.exe が起きない (Smart App Control に止められた・まだ入っていない) ときも tool を止めない (Claude Code 2.1.295 から) |
| `codex-hooks` | `%USERPROFILE%\.codex\hooks.json` の `PreToolUse` の matcher `Bash` に `& '<op-reason.exe>' '--hook' 'codex'` (guard と同じく winquote で組み、終了コードを返す行を足す。timeout 10)。Codex は hook ごとに中身の hash で信頼を覚えるので、足したとき (と中身を変えたとき) は Codex の `/hooks` で信頼し直す (締めの行が知らせる) |
| `agy-hooks` | `%USERPROFILE%\.gemini\config\hooks.json` のキー `dotfiles-op-reason` に、matcher `run_command` の `<op-reason.exe> --hook agy` (timeout 10)。agy は `cmd /c` で流し二重引用符を含められないので (guard と同じ)、引用符を付けずに書く。パスに空白などがあれば 8.3 の短いパスにし、それも取れなければ置かずに締めの行に知らせる (op-reason の README の引用符で囲んだ形は使わない) |
| `files` | `%LOCALAPPDATA%\op-reason\hook.json` (`nix/files/op-reason/hook.json`。Linux の `~/.config/op-reason/hook.json` と同じファイル。どのホストにも配るが、hook を登録しないホストでは読まれない)。forward は `hc exec` だけ (hc 0.1.22 の `hc run` は `--env` を受けず、足すと `hc run` が落ちる)。`ssh-commands` は `pf`。`deny-op` は false (0.13.0 から op-reason の hook も `op`・`op.exe` の直打ちを止めるが、この hook は中継を使うホストにしか登録しない。直打ちは、どのホストでも dotfiles の hook `op-guard` が止めるので、二重に止めない。0.12.0 までの op-reason は知らない欄として注意を出し、ほかの欄はそのまま読む) |

- hook の command は Install-OpReason.ps1 の既定の置き場所の `op-reason.exe` (版を上げても変わらないので、登録は書き換わらず Codex の信頼も外れない)。
  置き場所に無ければ、登録して締めの行に知らせる (手順 `op-reason` が入れる)
- hook は承認しない。書き換えたコマンドには、エージェントの権限の規則とモードがそのまま当たる。同じ呼び出しを書き換えるほかの hook と並べない
  (dotfiles の hook は書き換えを返さない)
- 確かめる: `dotfiles check --steps claude-hook,codex-hooks,agy-hooks` が揃っていると出る。Claude Code の `/hooks` に op-reason の行がある。Claude Code に
  「`ssh <host> true` を打って」と頼むと、まず hook に止められ、理由を付けて打ち直したコマンドで中継の窓に理由が出る

### op-reason の新しい版を出したとき

dotfiles が入れる版は自動では上がらない (依存の更新も見ない)。op-reason の repo で新しい版の Release を出したら、WSL の実行ファイルと
同じ PR で上げる:

1. Release の `op-reason-windows.msi` と `op-reason-windows.zip` を落とし、それぞれの SHA-256 を自分でも出して `.sha256` と同じかを確かめる
   (`sha256sum op-reason-windows.msi op-reason-windows.zip`)
2. zip を展開し、`op-reason-windows` の中身の値を出す (`Get-OpReasonTreeHash` と同じ値):

   ```sh
   cd op-reason-windows && find . -type f | sed 's|^\./||' | LC_ALL=C sort | while IFS= read -r f; do sha256sum -- "$f"; done | sha256sum
   ```

3. `win/pins.json` の `tools.op-reason` (`releases.<版>` に `msi`・`zip`・`tree` を足し、古い版の行は入っている版を
   名前で出すために残す) と `version`・上の「今は」を新しい版にする。`Install-OpReason.Tests.ps1` にも新しい版の値の行を足す
4. WSL の実行ファイル (`nix/pkgs/op-reason/default.nix` の `version` と 2 つの SHA-256) も同じ版にする
   ([`nix/README.md`「op-reason の新しい版を出したとき」](../nix/README.md#op-reason-の新しい版を出したとき))
5. `Install-OpReason.Tests.ps1` を流して PR を出す
6. merge したら、入れるマシンで Windows の `dotfiles --self-update apply` (Windows の部品が入れ替わる) と WSL の `~/dotfiles/setup --self-update --update`
   (WSL の実行ファイルが上がる) を流す。op の呼び出しの途中で止まったら、終わってから `Install-OpReason` で揃える。WSL の側で入るものが新しい
   版の窓に頼る版 (0.3.0。`pjp-op-env` が理由から読む参照を外した。0.5.0〜0.9.1 は頼らない) と、SSH の中継を使うホストの 0.10.0 (WSL の
   `op-reason-ssh` が呼び出しの事実を `ssh.exe` の頭の引数で渡し、前の中継は環境からしか読まない) では、Windows の部品を先に揃えてから switch する
   ([`nix/README.md`「op-reason の新しい版を出したとき」](../nix/README.md#op-reason-の新しい版を出したとき)の 5.)。そのときは、
   switch の前に Windows で `dotfiles apply` (runner を使わない Windows は `Install-OpReason`) で揃える

### Install-OpReason.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (表・中身の値の作り方・版の決め方・plan・状態の表) と、落とす・プロセスを偽物に差し替えた流れ (SHA-256 が合わないと
  置かない・動いていると止まる・入れ替えが落ちたら戻す・途中の物を残さない) は、`op-reason/Install-OpReason.Tests.ps1` で確かめる。
  zip の展開と置き場所の入れ替えは、一時ディレクトリの本物のファイルで流す。Linux の pwsh で流すので Windows には触らない
  (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/op-reason/Install-OpReason.Tests.ps1
  ```

- 落とす・動いているかを見る本物の部分は、実機で置き場所を一時ディレクトリに向けて確かめる (本物の置き場所には触らない)。
  ただし、op-reason の MSI の登録がある PC では、2 行目 (`-Check` の無い行) を既定の MSI 方式で流さない。本物の登録を「別の置き場所の
  登録」として外してから、一時ディレクトリへ入れる (本物の置き場所の中身・`PATH`・スタートメニューも外れる。控えの無い登録も、導入元を
  置いて外す)。その PC で触らないのは `-Check` の行と、`-Method zip` を付けた行だけ:

  ```powershell
  $t = Join-Path $env:TEMP 'op-reason-try'
  & "$HOME\.config\powershell\Install-OpReason.ps1" -InstallDir "$t\Programs\op-reason" -Check
  & "$HOME\.config\powershell\Install-OpReason.ps1" -InstallDir "$t\Programs\op-reason"
  Remove-Item -Recurse -Force $t
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コード (0・1・3) と、状態の表の見出し (`op-reason (GitHub の Release`)
  で分かれる (締めの行は見ない。runner は、版は揃っていて SSH の中継だけが違うときの「⚠️ SSH の中継が揃っていない」を、行の字を替えるのに
  だけ見る)。変えるときは向こうも直す (runner の試験が本物の ps1 の `-Check` を流して確かめる)
- SSH の中継の流れ (前の task からの移し・版上げで止めて起こし直す・off) は、偽の task と偽の lock と、op-reason の CLI (check・set・
  relay stop/start・get の終了コードと JSON) を真似る偽物で `Install-OpReason.Tests.ps1` が確かめる。本物の op-reason の CLI と Task Scheduler
  では、実機で `Install-OpReason -Check -SshRelay per-call` が 0 を返すことで見る ([SSH の中継](#ssh-の中継)。手順は dotfiles-private の ADR 098 の §7)
- 一時の置き場所 (`-InstallDir`) では `-SshRelay` は効かない (task と中継に触らない)
- 控えも導入元も無い登録を外す流れ ([控えも導入元も無い登録を外す](#控えも導入元も無い登録を外す)) は、登録の事実 (本物は COM の `ProductInfo`)
  の偽物と、偽の `msiexec` で `Install-OpReason.Tests.ps1` が確かめる。偽の `msiexec` は、控えの実体が無い登録を外すとき、導入元の MSI
  (ProductCode で外すなら導入元の場所、MSI のパスで外すなら渡した MSI のフォルダーの、入れたときの名前のファイル) が登録の版の MSI と同じ
  中身のときだけ外し、ほかは 1612 を返す (MSI のパスで外すときに、渡した MSI が別の製品のものなら 1605)。登録が残ったままの `/i`
  (MajorUpgrade) は、その登録を外せなければ 1603 を返す。本物の `msiexec` が置いた MSI で外せるかは、その状態になった実機の
  `dotfiles apply --steps op-reason` でしか確かめられない (読むだけの `ProductInfo` と `-Check` は、その状態の実機の PowerShell 7 と
  Windows PowerShell 5.1 で確かめた)

## ask-reason

`ask-reason/Install-AskReason.ps1` は、Windows の ask-reason (自作の OSS ([pollenjp/ask-reason](https://github.com/pollenjp/ask-reason))。AI のコーディング
エージェントが人に何かを求めるコマンド (UAC・ブラウザのサインインなど) を打つ直前に、理由・求められるもの・呼び手・場所・コマンドの窓を出す) を、
GitHub の Release から固定した版の per-user の MSI (`ask-reason-windows.msi`。管理者の権限・UAC は要らない) で入れる。runner は、入れたホストの
Windows の Claude Code・Codex・agy に hook (`ask-reason.exe hook claude|codex|agy`) も登録する ([ask-reason の hook](#ask-reason-の-hook))。WSL の
ask-reason ([`nix/README.md`「ask-reason」](../nix/README.md#ask-reason)) も、窓はこの `ask-reason.exe` に出させる。守る決まりは 1 つで、
**ask-reason の窓の無い確認の画面 (UAC・ブラウザのサインイン) は断る**。

- 入れて揃えるのは runner の手順 `ask-reason` (order 49。hook の手順 (50) より先。[runner の手順](#runner-の手順))。on/off はホストの値の
  `[tools] windowsAskReason` (all で on、minimum では off)。WSL で使うなら、同じ PC の WSL の Nix の値の `dotfiles.askReason.enable` も on にする
  (all の WSL では既定で on)。runner を使わない Windows では、ask-reason の README の「On Windows」の手順で手で入れる (置き場所を下の既定にすれば、
  WSL の既定の `ASK_REASON_EXE` のまま使える)
- 置き場所は `%LOCALAPPDATA%\Programs\ask-reason`。MSI は `ADDLOCAL=Core,PathExe,StartMenuShortcut` (0.2.0 以前は `Core,PathExe`) で入れ、このフォルダーをユーザーの `PATH` の末尾に足し、スタートメニューに `ask-reason` (設定の窓) のショートカットを置く (新しく
  開く端末から `ask-reason log`・`ask-reason rules` を打てる。WSL は `wsl --shutdown` の後に `PATH` でも見つける。WSL の ask-reason は既定で
  `ASK_REASON_EXE` でこの場所を指すので、`PATH` を待たない)。「インストールされているアプリ」にも出る
- 版と MSI の SHA-256 (`msi`)・zip の SHA-256 (`zip`)・中身の値 (`tree`) は `win/pins.json` の `tools.ask-reason` (`version` は今は `0.4.0`、`releases.<版>`) で固定する。`msi` と `zip` は Release に置いた `.sha256` の中身と同じ。WSL の実行ファイルの版
  (`nix/pkgs/ask-reason/default.nix` の `version`) と同じにする (試験が突き合わせる。WSL の側が渡す依頼の形の版が変わった版どうしでは窓が出ない)
- 自作のアプリの Release なので、type-clipboard・op-reason と同じく公開からの猶予 (7 日) は置かない。中身は SHA-256 で固定する
- `ask-reason.exe` と MSI には署名が無い。Smart App Control (SAC) がオンで止められる PC では使えない (zip で置いても同じ exe が止められるので、
  op-reason の `-Method zip` のような逃げ道は持たない)。MSI が止められると `Install-AskReason` はそのわけとログの場所を出し、何も変えずに止まる。
  そのときはホストの値の `windowsAskReason` を外す (hook の手順は、起きない exe を登録しない。[ask-reason の hook](#ask-reason-の-hook))
- 表示の言語 (`ASK_REASON_LANG`) は dotfiles では決めない (既定は英語。日本語にするならユーザーの環境変数に `ASK_REASON_LANG=ja`。runner が UAC の前に
  出す窓だけは、決めていなければ日本語にする。[UAC の前の窓 (runner)](#uac-の前の窓-runner))。規則
  (`%LOCALAPPDATA%\ask-reason\rules.json`) は `nix/files/ask-reason/rules.json` (Linux の `~/.config/ask-reason/rules.json` と同じファイル) を
  manifest (`base = "nix"`、手順 `files`) で配り、Playwright Extension 接続許可の 2 段階承認 (`playwright-cli-attach`、`wait: true`) などの追加の規則を
  入れる (ask-reason は読むだけで書かず、ask-reason を入れないホストでは読まれない)。記録 (`%LOCALAPPDATA%\ask-reason\log.jsonl`) にも触らない

| 打つもの | すること |
| --- | --- |
| `Install-AskReason -Check` (PowerShell) | 差を出すだけ (ネットワークも使わない)。揃っていれば終了コード 0、版のずれ・Feature (PATH・スタートメニュー) のずれ・MSI の登録の無い中身があれば 1、入っていなければ 3 |
| `Install-AskReason` (PowerShell) | 入れる・揃える。入っている版と登録の版が固定した版で、望む Feature (PATH・スタートメニュー) も付いていれば何もしない |
| `dotfiles check --steps ask-reason` (PowerShell。runner) | `-Check` だけを流し、締めの表に揃っている・入っていない (apply で入れる)・揃っていない (apply で揃える) を出す |
| `dotfiles apply --steps ask-reason,claude-hook,codex-hooks,agy-hooks` (PowerShell。runner) | 入れる・揃え、hook を登録してよいかも確かめ直す (`dotfiles apply` でも毎回流れる。`--steps ask-reason` だけだと hook の手順は流れない) |

揃えるときにすること:

1. 置き場所の中身の値 (`Tree`) と、MSI の登録を読み、入っている版を決める (`ask-reason.exe --version` は聞かない)。登録は Windows Installer の API
   (COM の `WindowsInstaller.Installer` の `RelatedProducts`) で、ask-reason の MSI の UpgradeCode (`{83F3A81F-A213-4ECF-8F08-717DC1EF2128}`) から
   ProductCode と版を引く (COM を使えないときだけ、HKCU・HKLM の `Uninstall` と今のユーザーの `Installer\UserData\<SID>\Products\*\InstallProperties`
   を探す)。置き場所と PathExe・StartMenuShortcut の印は MSI が書く `HKCU\Software\pollenjp\ask-reason` から読む
2. 入っている版も登録の版も固定した版で、望む Feature (`PathExe` と、0.3.0 以降は `StartMenuShortcut`) も付いていれば、何も打たない (同じ版の MSI を `/i` で打たない。入れ直し (再構成) になり、
   入れたときの MSI が無いと 1603 で落ちうるため)
3. 入れる・入れ替えるなら、Release (`https://github.com/pollenjp/ask-reason/releases/download/v<版>/ask-reason-windows.msi`) から置き場所の隣
   (`ask-reason.download-<PID>.msi`) に落とし、SHA-256 が表の `Msi` と合うときだけ次へ進む (合わなければ落とした物を消して何も変えずに止まる)
4. 置き場所に中身があれば (MSI の登録の無い中身 (zip を手で置いたものなど) も、前の版の MSI の中身も)、隣 (`ask-reason.old-<PID>`) へよける。
   登録の版が固定した版と同じ・新しい・読めない、または別の置き場所の登録なら、先に `msiexec /x <ProductCode> /qn /norestart /l*v <ログ>` で外す
   (新しい版の登録は、MSI の MajorUpgrade が下げるのを 1603 で断る。外すのは Windows Installer の手元の控えで済み、入れたときの MSI は要らない。
   登録がもう無い 1605 は外せたとみなす)。古い版の登録は外さず、MajorUpgrade に上げさせる
5. `msiexec /i <msi> /qn /norestart INSTALLFOLDER="<置き場所>" ADDLOCAL=Core,PathExe,StartMenuShortcut /l*v <ログ>` (0.2.0 以前は `Core,PathExe`) で入れ、入った中身が表の `Tree` と合うかを
   確かめる。`/x`・`/i` が落ちたり中身が合わなかったりしたら、入れかけた MSI の登録 (前からあって外していない登録と違うもの) を `/x` で外し、
   よけた中身を元に戻して、ログの場所を出して止まる (入れかけた登録を外せなければ、登録が残ったことと外すコマンドを出す)
6. 通ったら、よけた中身・落とした MSI・ログを消し、状態を読み直して確かめる

- 入れ替えが要るときに置き場所の `ask-reason.exe` が動いている (開いている窓・答えを待っている hook・`ask-reason run` の途中) と、何も変えずに
  止まって PID を出す (管理者として動いていてパスが読めないものも数える)。窓を閉じるか、そのコマンドが終わってから打ち直す
- 入れ替えの間 (数秒) は置き場所に `ask-reason.exe` が無いので、その間に Claude Code が打つ shell のコマンドは、hook が起きずに止まる
  (`onFailure: "block"`。打ち直せば通る)
- 止められた実行 (runner の時間切れなど) が隣に残した途中の物 (`ask-reason.download-*`・`ask-reason.old-*`・`ask-reason.msi-*`) は、次に入れる
  ときに 10 分より古ければ消す
- PowerShell 7 でも Windows PowerShell 5.1 でも動く。SHA-256 は .NET で出す (PowerShell 7 から起こした 5.1 は PSModulePath を継ぎ、
  `Get-FileHash` が見つからないことがある)
- やめるときは、ホストの値の `windowsAskReason` を外して `dotfiles apply` を流す (hook を外す。runner は ask-reason を消さない)。消すなら、hook を
  外した後に **設定 → アプリ → インストールされているアプリ → ask-reason → アンインストール** で、ファイル・`PATH`・ショートカットをまとめて外す。順を逆にすると、
  Claude Code の PreToolUse は `onFailure: "block"` なので、全部の shell のコマンドが止まる (ask-reason の README の「On Windows」)

### ask-reason の hook

ask-reason の hook を、ask-reason を入れたホスト (ホストの値の `[tools] windowsAskReason`) の Windows の Claude Code・Codex・agy に登録する。
コマンドを打つ前は、規則に当たるコマンド (既定では `gsudo`・Windows の `sudo`・`runas`・`Start-Process -Verb RunAs` と、`gh auth login`・
`az login`・`gcloud auth login`・`aws sso login` など) の前に窓を出し (UAC の規則は「続ける」を待つ。答えが無いか「やめる」ならコマンドを断る)、
理由が無ければ理由の付け方を添えて断る。打った後は窓を閉じ、記録に終わりを書く。規則に当たらないコマンドには何もしない。hook は承認しない・
コマンドを書き換えない。Linux の側 ([`nix/README.md`「ask-reason」の「hook」](../nix/README.md#hook)) と同じ決まり。

| 手順 | 置くもの |
| --- | --- |
| `claude-hook` | `%USERPROFILE%\.claude\settings.json` の `PreToolUse`・`PostToolUse`・`PostToolUseFailure` の matcher `Bash\|PowerShell` に、exec form で 1 件ずつ: `{"type": "command", "command": "<%LOCALAPPDATA%\Programs\ask-reason\ask-reason.exe>", "args": ["hook", "claude"], "timeout": 90, "onFailure": "block"}` (`PreToolUse`) と、`timeout` 30 で `onFailure` を書かないもの (後の 2 つ。0 以外で終わったコマンドの後は `PostToolUseFailure` にだけ来る) |
| `codex-hooks` | `%USERPROFILE%\.codex\hooks.json` の `PreToolUse` (timeout 90) と `PostToolUse` (timeout 30) の matcher `Bash` の末尾に、`& '<ask-reason.exe>' 'hook' 'codex'` (guard と同じく winquote で組み、終了コードを返す行を足す)。Codex は hook ごとに中身の hash で信頼を覚えるので、足したとき (と中身を変えたとき) は Codex の `/hooks` で信頼し直す (締めの行が知らせる)。Codex は落ちた hook のコマンドを止めない |
| `agy-hooks` | `%USERPROFILE%\.gemini\config\hooks.json` のキー `dotfiles-ask-reason` に、matcher `run_command` の `<ask-reason.exe> hook agy` (`PreToolUse` は timeout 90、`PostToolUse` は 30)。agy は `cmd /c` で流し二重引用符を含められないので (guard と同じ)、引用符を付けずに書く。パスに空白などがあれば 8.3 の短いパスにし、それも取れなければ置かずに締めの行に知らせる |
| `files` | `%LOCALAPPDATA%\ask-reason\rules.json` (`nix/files/ask-reason/rules.json`。Linux の `~/.config/ask-reason/rules.json` と同じファイル。どのホストにも配るが、ask-reason を入れないホストでは読まれない)。Playwright Extension 接続許可の 2 段階承認 (`playwright-cli-attach`、`wait: true`) などの追加の規則 |

- 登録するのは、置き場所の `ask-reason.exe` が `--version` に「ask-reason <版>」と答えるときだけ。答えなければ (まだ入っていない・Smart App
  Control に止められた) 登録せず、前に登録したものも外して、締めの行に知らせる。Claude Code の `PreToolUse` は `onFailure: "block"` (hook が
  落ちる・時間切れのときもコマンドを止める。窓が答えを待つ間に hook が切られてもコマンドを通さないため) なので、起きない exe を登録すると、全部の
  shell のコマンドが止まる。手順 `ask-reason` (49) が先に入れるので、初めての `dotfiles apply` でも登録まで進む
- timeout は、窓が答えを待つ 60 秒より長くする (ask-reason の README の「Hooks」)。hook の command は既定の置き場所の `ask-reason.exe` (版を
  上げても変わらないので、登録は書き換わらず Codex の信頼も外れない)
- [op-reason の SSH の理由の hook](#op-reason-の-ssh-の理由の-hook) と並べて置く。Claude Code と Codex では、どちらも event の末尾の組 (Claude Code は
  合う hook を並べて流すので、並びは効かない)。agy は hook をキーの名前の順に流すので、`dotfiles-ask-reason` は guard と `dotfiles-op-reason`
  より前に流れ、op-reason の hook が頭に理由を足す前のコマンドを見る (ask-reason は、「続ける」の後に `OPREASON_` の変数だけを頭に足して打ち直された
  同じコマンドに、前の窓を引き継がせる。その照合は、書き換える前のコマンドを先に見た前提で組まれている)
- 前に登録したもの (Claude Code は command の名前が `ask-reason.exe` で args が `hook claude` の組、Codex は `ask-reason.exe` の名前の直後に引数の
  `'hook' 'codex'` の並び、agy はキー `dotfiles-ask-reason`) は、今の形でなければ置き直す。手で ask-reason の README の形で登録していたら、Claude Code の
  分は置き直すが、Codex と agy の README の形 (`ask-reason hook codex` だけの command・キー `ask-reason`) には触らないので、二重に動かないよう手で外す
- `windowsAskReason` が off のホストでは、dotfiles が置いたものだけを外す (Claude Code は command が既定の置き場所の `ask-reason.exe` のもの)。手で
  登録した ask-reason の hook (別の場所の exe・`PATH` の `ask-reason.exe`) は残す
- ask-reason を外すときは、先にホストの値の `windowsAskReason` を外して `dotfiles apply` を流し (hook が外れる)、それから「インストールされている
  アプリ」でアンインストールする。先にアンインストールすると、次の `dotfiles apply` で hook が外れるまで、Claude Code の Bash と PowerShell の
  コマンドが止まる (`onFailure: "block"`。ウイルス対策が exe を隔離したときも同じ)。止まったら、自分の PowerShell で
  `dotfiles apply --steps claude-hook` を流して外し、Claude Code を起こし直す (Claude Code は起こしたときの hook で動く)
- 確かめる: `dotfiles check --steps ask-reason,claude-hook,codex-hooks,agy-hooks` が揃っていると出る。Claude Code の `/hooks` に ask-reason の行がある。
  Claude Code に「理由を付けずに `gh auth login --help` を打って」と頼むと、hook が理由の付け方を添えて断る。`$env:ASK_REASON = '…'; ` を頭に付けて
  打ち直すと右上に窓が出て (`--help` なのでサインインには進まない)、コマンドが終わると閉じる。`ask-reason log` にその 2 つが残る

### UAC の前の窓 (runner)

`dotfiles apply` が UAC の確認の出る手順を打つ直前に、runner は ask-reason の窓を出して「続ける」を待つ。UAC の確認は画面を暗くしてほかの窓を
隠すので、どの手順の何のための確認かを、UAC より前に読んで決められるようにする。hook と違い、エージェントでなく runner が出す窓で、人が自分で
`dotfiles apply` を打ったときも出る。

- 出すのは apply で実際に打つときだけ (`-Check` で入れる・揃えると決まった後)。check・`--dry-run` では出さない。出す所は 3 つ:
  - UAC の出る ps1 の手順 ([runner の手順](#runner-の手順) の表で「UAC の確認が出る」と書いた手順。machine スコープの winget のアプリ・`chrome`・
    `claude-desktop`・`openssh`・`sshd`・`tailscale`・`google-ime-install`・`privacy-machine` など) が ps1 を打つ前
  - `claude-accounts` が、settings.json・CLAUDE.md の symlink を昇格した cmd の `mklink` で張る前 (直に張れたときは昇格しないので出さない。
    `claude-account add` はホストの値を読まないので出さない)
- 窓の中身: 理由は「dotfiles apply の手順 <id>: <手順の題> (入れる|揃える)」(`claude-accounts` は張る symlink の数)、求めるものは UAC
  (`--kind uac`)、コマンドは打つ ps1 と引数 (`claude-accounts` は `cmd.exe /d /c mklink …`)、場所は dotfiles の clone。呼び手 (person か、Claude
  Code などのエージェント) は ask-reason が親のプロセスから決める。言語は、`ASK_REASON_LANG` を決めていなければ日本語 (`ja`) にする
- 「続ける」なら打ち、打ち終えたら窓を閉じる (`ask-reason close`)。端末の「UAC の確認が出ます」の行もこれまでどおり出す
- 「やめる」か、120 秒答えが無ければ、その手順は打たない (UAC も出ない)。締めの表にその手順の ⚠ の行 (入れる手順は「入れていない」、揃える
  手順は「揃えていない」。`claude-accounts` は symlink の行) と、打ち直し方 (`dotfiles apply --steps <id>`) を出し、次の手順へ進む
- 次のときは窓を出さずに、今までどおり端末の行だけで打つ: ホストの値の `windowsAskReason` が off・置き場所に `ask-reason.exe` が無い・窓を開け
  ない (`no-window`。SSH の会話など)・`ask-reason.exe` を起こせない (Smart App Control に止められたなど。`!!` の行で知らせる)
- 出さない所: `Install-*.ps1` を PowerShell で手で打ったとき・bootstrap (ask-reason を入れる前に動く)・runner の手順 `bootstrap` の `-Upgrade`
  ([古い Git と gh を上げる (-Upgrade)](#古い-git-と-gh-を上げる--upgrade))
- 口は runner の `win/runner/src/steps/prompt_notice.rs` (人の操作の前の知らせ。今の実装は ask-reason の窓だけ)

### ask-reason の新しい版を出したとき

dotfiles が入れる版は自動では上がらない (依存の更新も見ない)。ask-reason の repo で新しい版の Release を出したら、WSL の実行ファイルと
同じ PR で上げる:

1. Release の `ask-reason-windows.msi` と `ask-reason-windows.zip` を落とし、それぞれの SHA-256 を自分でも出して `.sha256` と同じかを確かめる
   (`sha256sum -c ask-reason-windows.msi.sha256 ask-reason-windows.zip.sha256`)
2. zip を展開し、`ask-reason-windows` の中身の値を出す (`Get-AskReasonTreeHash` と同じ値):

   ```sh
   cd ask-reason-windows && find . -type f | sed 's|^\./||' | LC_ALL=C sort | while IFS= read -r f; do sha256sum -- "$f"; done | sha256sum
   ```

3. `win/pins.json` の `tools.ask-reason` (`releases.<版>` に `msi`・`zip`・`tree` を足し、古い版の行は入っている版を名前で出す
   ために残す) と `version`・上の「今は」を新しい版にする。`Install-AskReason.Tests.ps1` にも新しい版の値の行を足す。MSI の UpgradeCode
   (ask-reason の `installer/windows/ask-reason.wxs`) が変わっていないことも見る (`Get-AskReasonUpgradeCode`)
4. WSL の実行ファイル (`nix/pkgs/ask-reason/default.nix` の `version` と 2 つの SHA-256) も同じ版にする
   ([`nix/README.md`「ask-reason の新しい版を出したとき」](../nix/README.md#ask-reason-の新しい版を出したとき))
5. `Install-AskReason.Tests.ps1` を流して PR を出す
6. merge したら、Windows の `dotfiles --self-update apply` (手順 `ask-reason`) と WSL の `~/dotfiles/setup --self-update --update` を流す (Windows が先)。
   `ask-reason.exe` が動いていて入れ替えられなかったら、窓を閉じるか、そのコマンドが終わってから `Install-AskReason` で揃える

### Install-AskReason.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (表・中身の値の作り方・版の決め方・plan・状態の表) と、落とす・msiexec・MSI の登録・動いているプロセスを偽物に差し替えた流れ
  (SHA-256 が合わないと入れない・動いていると止まる・落ちたら戻す・同じ版や新しい版の登録は外してから入れる・途中の物を残さない) は、
  `ask-reason/Install-AskReason.Tests.ps1` で確かめる。置き場所の入れ替えは、一時ディレクトリの本物のファイルで流す。Linux の pwsh で流すので Windows
  には触らない (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/ask-reason/Install-AskReason.Tests.ps1
  ```

- 落とす・msiexec・登録を読む本物の部分は、実機で置き場所を一時ディレクトリに向けて確かめる。`-Check` は何も変えない。`-Check` を付けずに
  流すと、登録は同じ UpgradeCode のものを読むので、既定の置き場所に入っている PC では、その登録を「別の置き場所の MSI」として外してから入れる。
  入れて試すのは、ask-reason の入っていない PC でする:

  ```powershell
  $t = Join-Path $env:TEMP 'ask-reason-try'
  & "$HOME\.config\powershell\Install-AskReason.ps1" -InstallDir "$t\Programs\ask-reason" -Check
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コード (0・1・3) と、状態の表の見出し (`ask-reason (GitHub の Release`) で分かれる (締めの行は見ない)。
  変えるときは向こうも直す (runner の試験が本物の ps1 の `-Check` を流し、見出しと締めの行の字も見る)

## link-picker

`link-picker/Install-LinkPicker.ps1` は、Windows の link-picker (自作の OSS ([pollenjp/link-picker](https://github.com/pollenjp/link-picker))。リンクを押す
たびに、開くブラウザの profile と仮想デスクトップを選ぶ窓を出す。Windows の既定のブラウザにして使う) を、GitHub の Release から固定した版の
per-user の MSI (`link-picker-windows-x64.msi`。管理者の権限・UAC は要らない) で入れる。Windows Installer を使えない PC (管理の決まりで MSI を
止めているなど) では、同じ Release の zip (`link-picker-windows-x64.zip`) の `link-picker.exe install` で入れる。既定のブラウザは替えない
(Windows はアプリに替えさせない。人が **設定 → アプリ → 既定のアプリ** で選ぶ。[既定のブラウザ](#既定のブラウザ))。

- 入れて揃えるのは runner の手順 `link-picker` (order 97。[runner の手順](#runner-の手順))。on/off はホストの値の `[tools] windowsLinkPicker`
  (all で on、minimum では off)。入れ方と MSI の任意の部品は `[linkPicker]` ([ホストの値](#ホストの値)):

  ```toml
  [tools]
  windowsLinkPicker = true

  [linkPicker]                  # 書かなければ msi で、部品は MSI の既定と同じ (登録・スタートメニュー)
  installMethod = "msi"         # zip は Windows Installer を使えない PC 向け (link-picker.exe install)
  desktopShortcut = false       # true でデスクトップにも Link Picker を置く (msi のときだけ)
  userPath = false              # true で置き場所をユーザーの PATH に足す (msi のときだけ。新しい端末から link-picker --settings を打てる)
  ```

- 置き場所は `%LOCALAPPDATA%\Programs\link-picker` (MSI と `install` の既定)。MSI は `ADDLOCAL=Core,Registration,StartMenuShortcut` (選んだら
  `DesktopShortcut`・`UserPath` も足す) で入れ、今のユーザーのブラウザとして登録し (`HKCU` の `Software\Clients\StartMenuInternet\LinkPicker` など)、
  スタートメニューに Link Picker (設定の窓を開く) を置く。「インストールされているアプリ」にも出る。設定と控え (`%APPDATA%\link-picker`) には触らない
- 版と MSI の SHA-256 (`msi`)・zip の SHA-256 (`zip`)・中の `link-picker.exe` の SHA-256 (`exe`)・MSI の ProductCode (`product_code`) は `win/pins.json` の `tools.link-picker` (`version` は今は `0.1.6`、`releases.<版>`) で固定する。`msi` と `zip` は Release に
  置いた `.sha256` の中身と同じ
- 自作のアプリの Release なので、type-clipboard・op-reason・ask-reason と同じく公開からの猶予 (7 日) は置かず、依存の更新と `pin-updates` にも載せない
  ([link-picker の新しい版を出したとき](#link-picker-の新しい版を出したとき))。中身は SHA-256 で固定する
- `link-picker.exe` と MSI には署名が無い。Smart App Control (SAC) がオンで止められる PC では MSI も exe も止められるので、どちらの入れ方でも使えない。
  そのときはホストの値の `windowsLinkPicker` を外す

| 打つもの | すること |
| --- | --- |
| `Install-LinkPicker -Check` (PowerShell) | 差と、登録と既定のブラウザを出すだけ (ネットワークも使わない)。揃っていれば終了コード 0、版・部品・入れ方のずれ・MSI の登録の無い exe があるか、登録か既定のブラウザが違えば 1、入っていなければ 3 |
| `Install-LinkPicker` (PowerShell) | 入れる・揃える (`-Method zip`・`-DesktopShortcut`・`-UserPath` はホストの値に合わせて渡す)。入っている exe と登録の版が固定した版で、部品も揃っていれば何も打たない |
| `dotfiles check --steps link-picker` (PowerShell。runner) | `-Check` だけを流し、締めの表に揃っている・入っていない (apply で入れる)・揃っていない (apply で揃える) と、登録と既定のブラウザの ⚠ を出す |
| `dotfiles apply --steps link-picker` (PowerShell。runner) | 入れる・揃える (`dotfiles apply` でも毎回流れる) |

揃えるときにすること (MSI):

1. 置き場所の `link-picker.exe` の SHA-256 を表の `Exe` と突き合わせて、入っている版を決める (MSI は README とライセンスも置き、`install` は exe
   だけを置くので、中身全体の値では比べない)。MSI の登録は Windows Installer の API (COM の `WindowsInstaller.Installer` の `RelatedProducts`) で、
   link-picker の MSI の UpgradeCode (`{DFF64A84-6A35-4FC2-9346-A654E5EF2BAC}`) から ProductCode と版を引く (COM を使えないときだけ、HKCU・HKLM の
   `Uninstall` と今のユーザーの `Installer\UserData\<SID>\Products\*\InstallProperties` を探す)。置き場所と部品の印は、MSI が書く
   `HKCU\Software\pollenjp\link-picker` (`InstallDir`・`Registration`・`StartMenuShortcut`・`DesktopShortcut`・`UserPath`) から読む
2. 入っている exe と登録の版が固定した版で、部品も揃っていれば、何も打たない (ProductCode は問わない。同じ中身の別の build は入れ直さない)。
   そのときは入っている exe で、登録と既定のブラウザを確かめる ([既定のブラウザ](#既定のブラウザ))
3. 入れる・入れ替えるなら、Release (`https://github.com/pollenjp/link-picker/releases/download/v<版>/link-picker-windows-x64.msi`) から置き場所の隣
   (`link-picker.download-<PID>.msi`) に落とし、SHA-256 が表の `Msi` と合うときだけ次へ進む (合わなければ落とした物を消して何も変えずに止まる)
4. 置き場所に中身があれば (MSI の登録の無い exe (zip の `install` で置いたもの) も、前の MSI の中身も)、隣 (`link-picker.old-<PID>`) へよける
5. 登録の版が固定した版より古い、または同じ版で ProductCode が違う (別の build。PR の CI が作った MSI など) なら、`/x` せずに 6. の `/i` 1 回で
   上げる (link-picker の MSI は同じ版の別の build も MajorUpgrade で上げる。前の登録とブラウザの登録を外して入れ直すのが 1 つの入れ方の中で済み、
   落ちれば Windows Installer が前の登録に戻す。既定のブラウザの選択 (`UserChoice`) は Windows の側にあり、MSI は触らない)。登録の ProductCode が
   固定した MSI と同じ (部品を変えるとき)・登録の版が新しい・読めないなら、先に `msiexec /x <ProductCode> /qn /norestart /l*v <ログ>` で外す (同じ
   build の `/i` は入れ直し (再構成) になり、入れたときの MSI を探して 1603 で落ちうる。新しい版は MajorUpgrade が下げるのを断る。登録がもう無い
   1605 は外せたとみなす)。別の置き場所の登録も同じ決まりで、上がれるなら MajorUpgrade がその置き場所の中身を外す
6. `msiexec /i <msi> /qn /norestart INSTALLFOLDER="<置き場所>" ADDLOCAL=<部品> /l*v <ログ>` で入れ、入った `link-picker.exe` が表の `Exe` と合うかを
   確かめる。`/x`・`/i` が落ちたり exe が合わなかったりしたら、入れかけた MSI の登録 (前からあって外していない登録と違うもの) を `/x` で外し、
   よけた中身を元に戻して、ログの場所を出して止まる。5. で先に `/x` で外した登録は戻せない (入れたときの MSI が無い) ので、そのときは MSI の
   登録もブラウザとしての登録も無い形で止まり、⚠️ の行でそれと打ち直し方を出す (既定のブラウザにしていれば、打ち直すまでリンクが開かない。
   急ぐなら、置き場所の `link-picker.exe --settings` の設定の窓で **登録し直す** を押す)。MajorUpgrade の `/i` が落ちたときは、Windows Installer が
   前の登録に戻す
7. 通ったら、よけた中身・落とした MSI・ログを消し、状態を読み直して確かめ、入った exe で登録と既定のブラウザを確かめる

zip で入れるとき (`installMethod = "zip"`):

1. Release の `link-picker-windows-x64.zip` を置き場所の隣に落とし、SHA-256 が表の `Zip` と合えば隣 (`link-picker.new-<PID>`) に展開し、中の
   `link-picker-windows-x64\link-picker.exe` が表の `Exe` と合うことを確かめる (どちらかが合わなければ、何も変えずに止まる)
2. MSI が入っていれば、ここで `/x` で外す (MSI で入れているとき、`install` は何も変えずに断る)
3. 展開した exe の `install` を打つ。`install` は置き場所を `LOCALAPPDATA` から決めるので、置き場所は `<フォルダー>\Programs\link-picker` の形に
   限り、`LOCALAPPDATA` に `<フォルダー>` を渡す。`install` は自分を置き場所に写し、今のユーザーのブラウザとして HKCU に登録し、スタートメニューに
   ショートカットを置き、既定のアプリの設定の画面を開く (入れる・上げるたびに開く。閉じてよい)。置いた exe が表の `Exe` と合うかを確かめる
4. MSI を外した後に `install` が落ちたら、link-picker の入っていない形で止まるので、わけを直して `Install-LinkPicker -Method zip` を打ち直す

- 入れ替えが要るときに置き場所の `link-picker.exe` が動いている (選ぶ窓・設定の窓が開いている) と、何も変えずに止まって PID を出す (管理者として
  動いていてパスが読めないものも数える)。窓を閉じてから打ち直す
- 入れ替えの間 (数秒) は、置き場所に `link-picker.exe` が無く、ブラウザの登録も外れているので、その間に押したリンクは開かないことがある (押し直す)
- 止められた実行 (runner の時間切れなど) が隣に残した途中の物 (`link-picker.download-*`・`link-picker.new-*`・`link-picker.old-*`・`link-picker.msi-*`) は、
  次に入れるときに 10 分より古ければ消す
- PowerShell 7 でも Windows PowerShell 5.1 でも動く。SHA-256 は .NET で出す

### 既定のブラウザ

link-picker は既定のブラウザにして使うが、Windows はアプリに既定のブラウザを替えさせず、link-picker の MSI も `install` も替えない。runner も替えない。

- `-Check` と、揃えた後に、入っている exe (固定した版のときだけ) の `link-picker.exe --settings check registered=on default-browser=on --json` で確かめ、
  違えば状態の表の行 (⚠) と締めの行 (⚠️) に出して終了コード 1 にする。runner はこれを人の切り替える設定として読み、版と部品が揃っていれば入れ直さずに、
  締めの表に ⚠ の行を足す (`dotfiles check` の終了コードにも数える):
  - `Link Picker が既定のブラウザ (http・https) でない`: スタートメニューの Link Picker (設定の窓) の **既定のアプリの設定を開く** を押し、出た画面で
    **HTTP** と **HTTPS** の既定を Link Picker にする (**設定 → アプリ → 既定のアプリ → Link Picker** でも同じ)
  - `link-picker がブラウザとして登録されていない (置き場所の exe で)`: 設定の窓の **登録し直す** を押してから、上のとおり既定にする (設定の窓で
    **登録を解除する** を押した・ほかの置き場所の exe で登録した、など)
- 確かめられない (exe が起きない・答えを読めない) ときは、知らせるだけの行 (·) にする (終了コードには数えない)。Smart App Control に止められて
  いれば、この PC では link-picker を使えない
- link-picker を既定のブラウザにしない PC なら、ホストの値の `windowsLinkPicker` を外す (⚠ の行が出続けるため)

### link-picker をやめる

- ホストの値の `windowsLinkPicker` を外す (runner は link-picker を消さない)
- 消すなら、先に **設定 → アプリ → 既定のアプリ** でほかのブラウザを既定にしてから、MSI で入れたものは **設定 → アプリ → インストールされている
  アプリ → Link Picker → アンインストール** で外す (ファイル・登録・ショートカット・`PATH` の項目を消し、設定と控え (`%APPDATA%\link-picker`) は残す)。
  zip の `install` で入れたものは `& "$env:LOCALAPPDATA\Programs\link-picker\link-picker.exe" uninstall | Out-String` (設定と控えも消す)。既定の
  ブラウザのまま外すと、リンクを押したときに Windows が開くアプリを聞き直す

### link-picker の新しい版を出したとき

dotfiles が入れる版は自動では上がらない (依存の更新も見ない)。link-picker の repo で新しい版の Release を出したら:

1. Release の `link-picker-windows-x64.msi` と `link-picker-windows-x64.zip` を落とし、それぞれの SHA-256 を自分でも出して `.sha256` と同じかを
   確かめる (`sha256sum -c link-picker-windows-x64.msi.sha256 link-picker-windows-x64.zip.sha256`)
2. zip を展開し、中の `link-picker.exe` の SHA-256 を出す (`sha256sum link-picker-windows-x64/link-picker.exe`)。MSI の中の exe も同じかを見る
   (MSI は zip から作る。`nix shell nixpkgs#msitools -c msiextract link-picker-windows-x64.msi` で出る `Programs/link-picker/link-picker.exe`)
3. MSI の ProductCode と UpgradeCode を読む (`nix shell nixpkgs#msitools -c msiinfo export link-picker-windows-x64.msi Property`)。UpgradeCode が
   `Get-LinkPickerUpgradeCode` と同じかを見る (link-picker の `installer/windows/link-picker.wxs`)
4. `win/pins.json` の `tools.link-picker` (`releases.<版>` に `msi`・`zip`・`exe`・`product_code` を足し、古い版の行は入っている版を
   名前で出すために残す) と `version`・上の「今は」を新しい版にする。`Install-LinkPicker.Tests.ps1` の表の値の行と既定値の行も
   新しい版にする (`Test-InstallLinkPicker.ps1` は `-Version` の既定値を読む)
5. `Install-LinkPicker.Tests.ps1` を流して PR を出す (CI の `link-picker-msi` が、Windows の runner で新しい版を本当に入れて試す)
6. merge したら、Windows で `dotfiles --self-update apply` (手順 `link-picker`) を流す。`link-picker.exe` が動いていて入れ替えられなかったら、窓を
   閉じてから `Install-LinkPicker` で揃える

### Install-LinkPicker.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (表・版の決め方・plan・部品・状態の表・`--settings check` の読み方) と、落とす・msiexec・MSI の登録・`link-picker.exe`・動いている
  プロセスを偽物に差し替えた流れ (SHA-256 が合わないと入れない・動いていると止まる・落ちたら戻す・同じ版の別の build は `/x` しない・同じ build と
  新しい版の登録は外してから入れる・zip は確かめてから MSI を外す・途中の物を残さない) は、`link-picker/Install-LinkPicker.Tests.ps1` で確かめる。
  zip の展開と置き場所の入れ替えは、一時ディレクトリの本物のファイルで流す。Linux の pwsh で流すので Windows には触らない (このファイルは manifest に
  無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/link-picker/Install-LinkPicker.Tests.ps1
  ```

- 試験の偽物は、作り物を `$script:` で引く (PowerShell の変数は大文字小文字を問わず、ps1 の関数の中の変数が、そこから呼ばれた偽物にも見えるので、
  同じ名前の変数が作り物を隠す)。`⚠️` で始まる行は `StartsWith('⚠️', [StringComparison]::Ordinal)` で探す (culture で比べると、ICU は異体字の
  印 U+FE0F を無視するので、`⚠ ` の行も当たる)
- 落とす・msiexec・`link-picker.exe` の本物の部分は、CI の `link-picker-msi` ([`.github/workflows/link-picker-msi.yml`](../.github/workflows/link-picker-msi.yml))
  が GitHub の Windows の runner で確かめる (`link-picker/Test-InstallLinkPicker.ps1`。runner のユーザーに本当に入れ、同じ版の別の build・部品の変更・
  下げる・開いている窓・zip への切り替えと戻しを流してから外す。ps1 は runner と同じ形 (`-Command`) で、pwsh と Windows PowerShell 5.1 の 2 つで流す)。
  手元の PC で入れて試すなら、link-picker の入っていない PC でする (`-InstallDir` をほかの場所へ向けても、登録は同じ UpgradeCode のものを読むので、
  入っている PC では既定の置き場所の MSI を移す)
- runner の `runner/src/steps/ps1.rs` は、終了コード (0・1・3)・状態の表の見出し (`link-picker (GitHub の Release`)・締めの行の印 (人の切り替える
  設定の「link-picker がこの置き場所の exe でブラウザとして登録されていない」「Link Picker が既定のブラウザでない」と、知らせの「link-picker.exe で
  登録と既定のブラウザを確かめられない」) で分かれる。変えるときは向こうも直す (runner の試験が本物の ps1 の `-Check` を流し、見出しと印の字と
  引数 (`-Method`・`-DesktopShortcut`・`-UserPath`) も見る)

## pJPD

`pjpd/Install-Pjpd.ps1` は、Windows の pJPD (自作の OSS ([pollenjp/pjpd](https://github.com/pollenjp/pjpd))。回路基板風の直交自動配線とマルチレイヤー
管理を備えた構成図エディタのデスクトップアプリ) を、GitHub の Release から固定した版の per-user の MSI (`pjpd-windows-x86_64.msi`。管理者の権限・UAC は
要らない) で入れる。Smart App Control (SAC) などで未署名の MSI が止められる環境では、同じ Release の zip (`pjpd-windows-x86_64.zip`) を展開して
入れる (`-Method zip`)。

- 入れて揃えるのは runner の手順 `pjpd` (order 97。[runner の手順](#runner-の手順))。on/off はホストの値の `[tools] windowsPjpd`
  (グループ `almost`・`all` で既定 on、`minimum` では off)。導入方式と `.json` ディスパッチャの登録は `[pjpd]` ([ホストの値](#ホストの値)):

  ```toml
  [tools]
  windowsPjpd = true

  [pjpd]                        # 書かなければ installMethod = "msi"・jsonDispatcher = true
  installMethod = "msi"         # zip は Smart App Control 等で未署名 MSI が止められる環境向けのフォールバック
  jsonDispatcher = true         # true (既定) で .json 自動判別ディスパッチャ (--json-dispatcher) も登録する
  ```

- 置き場所は `%LOCALAPPDATA%\Programs\pJPD` (MSI の既定の置き場所)。MSI は `ADDLOCAL=Core,PathExe,StartMenuShortcut` (+ `JsonDispatcher`、既定 ON) で
  入れ、ユーザーの `PATH`・スタートメニュー・HKCU 拡張子関連付け (`.pjpdjson` と任意で `.json` ディスパッチャ) を登録する。zip 方式では、展開中身を
  配置したあとスタートメニューショートカット (`pJPD.lnk`) を作成し、置き場所が既定のときだけ `pjpd.exe register` (`--json-dispatcher` あり/なし) を
  実行する
- 版と MSI の SHA-256 (`msi`)・zip の SHA-256 (`zip`)・展開中身の全ファイルの Tree ハッシュ (`tree`) は `win/pins.json` の `tools.pjpd` (`version` は今は `0.3.0`、`releases.<版>`) で固定する。MSI と zip の展開中身は完全 1:1 のため、入っている版は置き場所全体の Tree
  ハッシュで表から引く
- 自作のアプリの Release なので、type-clipboard・op-reason・ask-reason・link-picker と同じく公開からの猶予 (7 日) は置かず、依存の更新 (`pjp-dep-update`) と
  `pin-updates` にも載せない ([pJPD の新しい版を出したとき](#pjpd-の新しい版を出したとき))。中身は SHA-256 と Tree ハッシュで固定する
- 入れ替え時に置き場所の `pjpd-app.exe` または `pjpd-open.exe` が動いていれば、止めずに中断して PID を出す。窓を閉じてから打ち直す

| 打つもの | すること |
| --- | --- |
| `Install-Pjpd -Check` (PowerShell) | 差を出すだけ (ネットワークも使わない)。揃っていれば終了コード 0、差・移行・Feature 変更が要れば 1、入っていなければ 3 |
| `Install-Pjpd` (PowerShell) | 入れる・揃える (`-Method zip`・`-JsonDispatcher $false` はホストの値に合わせて渡す)。`-IfMissing` は未導入のときだけ入れ、既導入なら `-Check` と同じ |
| `dotfiles check --steps pjpd` (PowerShell。runner) | `-Check` だけを流し、締めの表に揃っている・入っていない (apply で入れる)・揃っていない (apply で揃える) を出す |
| `dotfiles apply --steps pjpd` (PowerShell。runner) | 入れる・揃える (`dotfiles apply` でも毎回流れる) |

### pJPD の新しい版を出したとき

dotfiles が入れる版は自動では上がらない (依存の更新も見ない)。pjpd の repo で新しい版の Release を出したら:

1. Release の `pjpd-windows-x86_64.msi` と `pjpd-windows-x86_64.zip` の SHA-256 を確かめ、zip を展開した `pjpd-windows-x86_64/` の Tree ハッシュを
   算出する (`Get-PjpdTreeHash`)
2. `win/pins.json` の `tools.pjpd` (`releases.<版>` に `msi`・`zip`・`tree` を足し、古い版の行は入っている版を名前で出すために残す) と
   `version`・上の「今は」を新しい版にする。`Install-Pjpd.Tests.ps1` の表の値の行と既定値の行も更新する
3. `pwsh -NoProfile -NonInteractive -File win/pjpd/Install-Pjpd.Tests.ps1` と `cargo test --locked --manifest-path win/runner/Cargo.toml -- pins pjpd` を流して PR を出す
4. merge したら、Windows で `dotfiles --self-update apply` (手順 `pjpd`) を流す (`pjpd-app.exe` / `pjpd-open.exe` が動いていれば閉じてから)

### Install-Pjpd.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する (Windows PowerShell 5.1 互換)
- 副作用の無い関数・Tree ハッシュ・zip 展開・偽物の msiexec / 登録 / ショートカット / `pjpd.exe` を使った流れは `pjpd/Install-Pjpd.Tests.ps1` で確かめる
  (実レジストリや実 `%LOCALAPPDATA%` には触らない)
- runner の `runner/src/steps/ps1.rs` は、終了コード (0・1・3)・状態の表の見出し (`pJPD (GitHub の Release`)・引数 (`-Method`・`-JsonDispatcher`) を読む。
  変えるときは向こうも直す (`steps::pjpd_ps1` が本物の ps1 の `-Check` を流して確かめる)

## ntn

`ntn/Install-Ntn.ps1` は、Notion の CLI の ntn を winget の `Notion.ntn` (zip の中の portable。管理者は要らない。x64 だけ) で入れ、
版を `-Version` の既定値 (今は `0.23.36`) の 1 か所で固定する ([ADR 055](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/055_win_ntn_claude_code_pin_updates_20261114T185136JST/README.md))。公式の手順も、Windows では winget だけ
(install script は Windows に対応しない)。WSL・Linux の ntn は別に `nix/pkgs/ntn` が入れる
([`nix/README.md`「ntn (Notion CLI) を Nix で入れる」](../nix/README.md#ntn-notion-cli-を-nix-で入れる))。

- 入れて揃えるのは runner の手順 `ntn` で、ホストの値の `[tools] windowsNtn = true` のマシン。既定は設定グループで決まり、グループ all で
  true (minimum では使うホストが書く。[ホストの値](#ホストの値))。既定と違う値にするなら、dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` に書く:

  ```toml
  [tools]
  windowsNtn = false
  ```

- false に戻しても runner は消さない (見なくなるだけ)。消すなら PowerShell で `winget pin remove --id Notion.ntn --exact` の後に
  `winget uninstall --id Notion.ntn --exact` を打つ
- ntn のログイン (`ntn login`) と設定は dotfiles では扱わない
- 置き場所は `%LOCALAPPDATA%\Microsoft\WinGet\Packages\Notion.ntn_Microsoft.Winget.Source_8wekyb3d8bbwe\ntn-x86_64-pc-windows-msvc\ntn.exe`
  (zip の中のディレクトリの下)

| 打つもの | すること |
| --- | --- |
| `Install-Ntn -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、差があれば 1、入っていなければ 3 (昇格した PowerShell で winget を打てなければ 1) |
| `Install-Ntn` (PowerShell) | 揃える (入れる・入れ替える (上げる・下げる)・pin を足す) |
| `dotfiles apply` (runner の手順 `ntn`。order 97) | 入っていなければ入れ、版か pin がずれていれば揃える。揃わなければ ⚠ で知らせる (runner は止めない) |
| `nix/scripts/check-winget-version.sh ntn` (WSL・CI) | 固定した版を winget の版の一覧と比べ、新しい版があれば知らせる ([後述](#ntn-の新しい版が出たとき))。GitHub Actions の `winget-versions` は、PR で固定した版が winget にあるかだけを確かめる (`--pinned-only`) |

揃えるときにすること ([winget の portable の道具](#winget-の-portable-の道具) の共通の枠。ghq・fzf・starship・mise も同じ):

1. 入っている版 (`ntn.exe --version`) と固定した版を比べる。違えば、先に `winget download` で固定した版の取得とハッシュを確かめ
   (落ちたら何も変えずに止まる)、pin を外し、`winget uninstall` してから `winget install --version` で入れる
2. 入れた後に `winget pin add` で `winget upgrade --all` から外す
3. 読み直して、版・pin・PATH で引かれる ntn を確かめる

- runner は版のずれも揃える (常駐するものも UAC も無いので)。手で `winget upgrade` した新しい版も、固定した版に下げる
- 入れ替えるときに置き場所の `ntn.exe` が動いていると、置き換えられないので何も変えずに止まり、PID とコマンドラインを出す
  (runner は ⚠ で知らせる)。終わらせてから `Install-Ntn` を打つ
- PATH で別の ntn (npm の global の `ntn.cmd`・cargo で入れた `ntn.exe` など) が先に引かれると、`-Check` の「PATH の ntn」が ⚠ に
  なり、外すディレクトリが ※ の行に出る。揃える手順では直らない (runner は揃えずに ⚠ で知らせる)。PATH は `.exe` のほか `.cmd`・
  `.bat`・`.ps1` も、PowerShell と同じくディレクトリの順に見る
- winget が置き場所をユーザーの PATH に足すマシン (example-host) と、`%LOCALAPPDATA%\Microsoft\WinGet\Links` に symlink を置くマシン
  (開発者モードなど) がある。どちらも winget のものとして読む
- 入れ替えの途中で `winget install` が落ちると、ntn が入っていない状態で止まることがある (取得は先に確かめてあるので稀)。そのときは
  `Install-Ntn` を打ち直す (`dotfiles apply` でも入る)
- 昇格した会話 (管理者として実行した端末) では、winget を打たずに止まる ([昇格した PowerShell では入れない](#昇格した-powershell-では入れない))。
  runner は ⚠ で知らせるので、昇格していない端末で流し直す

### ntn の新しい版が出たとき

固定した版より新しい版が winget に載って 7 日たつと、runner の `pin-updates` が知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。
出た日は winget-pkgs に載った日 (ntn は GitHub の release を出さない)。手で確かめる script と見送りの一覧は
[winget の新しい版を確かめる](#winget-の新しい版を確かめる)。

上げるとき:

1. 新しい版で `ntn --help` と使っているコマンドの振る舞いが変わっていないかを、WSL の ntn (同じ版を入れるのは `nix/pkgs/ntn`) か
   Windows で試して確かめる
2. `win/pins.json` の `tools.ntn.version` と、上の「今は」を新しい版にし、`Install-Ntn.Tests.ps1` を流して PR を出す
   (`winget-versions` が、書いた版が winget にあるかを確かめる)
3. merge したら、各マシンで `dotfiles --self-update apply` を流す (runner が揃える)。ntn が動いていて止まったら、終わらせてから `Install-Ntn`
4. `-Check` が「揃っている」になり、`ntn --version` が新しい版を出すことを確かめる

見送るとき: `ntn/skipped-versions.txt` に「版 理由」を 1 行足して commit する。版を戻すときは `-Version` を前の版にすれば、runner が下げる。

### Install-Ntn.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 入口は道具の表 (`Get-NtnTool`) だけを持ち、流れは共通の枠 ([WingetPortable.ps1 を書くときの注意](#wingetportableps1-を書くときの注意))
- 表の値 (版の読み方・exe の置き場所) と、表を渡した流れ (打つ winget・動いていると止まる・install が落ちたときの行) は `ntn/Install-Ntn.Tests.ps1` で
  確かめる。Linux の pwsh で流すので Windows には触らない (このファイルは manifest に無いので配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/ntn/Install-Ntn.Tests.ps1
  ```

- 締めの行 (`→ Install-Ntn で入れる`・`→ Install-Ntn で揃える`・`→ ※ の手順で直す`・`昇格した PowerShell では winget が ntn を入れない`) の文言は
  runner が読む。字は共通の枠が組む。変えるときは向こうも直す
- winget やプロセスに触る本物の部分は、実機で `-Check` と本番を打って確かめる

## Claude Code

`claude-code/Install-ClaudeCode.ps1` は、Claude Code (Anthropic のコーディング エージェントの CLI) を、GitHub の release (`anthropics/claude-code` の
tag `v<版>`) の zip (`claude-<target>.zip`。中身は `claude.exe` 1 つ) から入れる。版と target ごとの sha256 は `nix/pkgs/claude-code/releases.json` の
1 か所で固定し、Linux と macOS の home-manager が入れる claude (`nix/pkgs/claude-code`。`dotfiles.claude.enable`) と同じ版にする
([`nix/README.md`「`claude` は Nix の package で入れる」](../nix/README.md#claude-は-nix-の-package-で入れる)。設計は dotfiles-private の
`docs/superpowers/specs/2026-12-22-claude-code-github-release-design.md`)。前は winget の `Anthropic.ClaudeCode` の
portable で入れていた ([ADR 055](https://github.com/pollenjp/dotfiles-private/blob/main/docs/adr/055_win_ntn_claude_code_pin_updates_20261114T185136JST/README.md)) が、
winget には GitHub より数日遅れて載り、載らない版もあるのでやめた。前の形で入っていれば、`Install-ClaudeCode` が外す
([後述](#前に-winget-で入れた-claude-code))。PowerShell の `c` (agent-selector) が起動する `claude.exe` はこれ ([PowerShell](#powershell))。WSL の claude は、
Linux の home-manager が同じ版で入れる別のもの。

| 道具 | 取得元 | 固定した版 (`nix/pkgs/claude-code/releases.json`) | 置き場所 |
| --- | --- | --- | --- |
| Claude Code | GitHub の release の `claude-win32-x64.zip` (arm64 は `claude-win32-arm64.zip`) | `2.1.354` | `%LOCALAPPDATA%\Programs\claude-code\claude.exe`。ユーザーの PATH の末尾に `%LOCALAPPDATA%\Programs\claude-code` |

- 入れて揃えるのは Windows の runner の手順 `claude-code` (order 97。clone の `nix/pkgs/claude-code/releases.json` を `-ReleasesFile` で渡す) で、ホストの値の
  `[tools] windowsClaudeCode = true` のマシン。既定は設定グループで決まり、グループ all で true (minimum では使うホストが書く。[ホストの値](#ホストの値))。
  false に戻しても runner は消さない
- Claude Code の設定 (`%USERPROFILE%\.claude`) は [Claude Code の設定](#claude-code-の設定) の手順が配る。ログインは dotfiles では扱わない
- Git for Windows は入れない。無ければ Claude Code は Bash tool の代わりに PowerShell tool で動く (公式)
- Claude Code の自動更新は止める ([後述](#置き場所と自動更新))。版は `releases.json` を上げる PR で上げる
- 入れた後は、新しい PowerShell を開くと `claude` と打てる (`Install-ClaudeCode` がユーザーの PATH に足すのは、これから開く PowerShell の分。herdr-app の
  中の端末なら herdr-app を上げ直してから)
- 消すなら、Windows で開いている Claude Code の会話を閉じてから `%LOCALAPPDATA%\Programs\claude-code` を消し、ユーザーの環境変数 `Path` から
  `%LOCALAPPDATA%\Programs\claude-code` の行を外す (昇格は要らない)

| 打つもの | すること |
| --- | --- |
| `Install-ClaudeCode -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、差があれば 1、入っていなければ 3、確かめられない (固定した版のファイルの誤りなど) なら 2 (この PC の CPU に合う zip が無ければ、入っていなくても 1)。自動更新を止めているかも見る |
| `Install-ClaudeCode` (PowerShell。昇格していないもの) | 揃える (入れる・入れ替える (上げる・下げる)・署名の合わないものを入れ直す・ユーザーの PATH に置き場所を足す・前に winget で入れたものを外す) |
| `Install-ClaudeCode -InstallDir <一時ディレクトリ>` (PowerShell) | 置き場所だけを替えて本番と同じく入れる (試すとき。ユーザーの PATH・前の winget のもの・自動更新の設定には触らず、見ない) |
| `dotfiles apply --steps claude-env,claude-code` (PowerShell) | runner の手順で揃える (`windowsClaudeCode` が on のホストだけ。`claude-env` が自動更新を止める env を書き、`claude-code` は入っていなければ入れ、版・ユーザーの PATH・前の winget のものがずれていれば揃える。PATH で別の claude が先に引かれる・昇格した会話で前の winget のものを外せない・winget の記録の無い残り・自動更新が止まっていないは知らせるだけ) |
| `nix/scripts/check-claude-code-version.sh` (WSL・CI) | 固定した版の release の asset の digest と、Anthropic の鍵で署名した `SHASUMS256.txt` の行が `releases.json` の sha256 と同じかを確かめ、新しい版を知らせる ([後述](#claude-code-の新しい版が出たとき))。GitHub Actions の `claude-code-version` は、固定した版を変える PR と merge の後の main で、新しい版を見ない形 (`--pinned-only`) で流す |

### 置き場所と自動更新

- 入れるときは、落とした zip の sha256 を `releases.json` の値と照らし (CI が、release の `SHASUMS256.txt` (Anthropic の鍵で署名した `SHASUMS256.txt.sig` を
  確かめたもの) と GitHub の asset の digest で照らした値)、`System32\tar.exe` で隣の `claude-code.new` に展開してから、`claude.exe` の Authenticode (Valid で、
  発行先の頭が `CN="Anthropic, PBC", O="Anthropic, PBC", L=San Francisco, S=California, C=US` (EV の証明書なので、後ろに `SERIALNUMBER` などが続く)、発行元が
  DigiCert の `DigiCert Trusted G4 Code Signing RSA4096 SHA384 <年> CA<番号>`) と `claude.exe --version` を確かめる。どれかが合わなければ何も変えずに止まる
- 前の版は `claude-code.old` に退けて入れ替え、終わったら消す (入れ替えに失敗したら前の版を戻す)。名前を変える・消すのが一時的に断られたら
  (入れたばかりの exe をウイルス対策が調べている間など)、250 ms おきに 30 秒まで打ち直す ([Codex CLI](#package-の形と置き場所) と同じ)
- 入れ替えるときに置き場所の `claude.exe` が動いている (Windows で Claude Code の会話を開いている) と、Windows が exe を lock するので、何も変えずに止まって
  PID とパスを出す (runner は ⚠ で知らせる)。会話を全部閉じてから、昇格していない PowerShell で `Install-ClaudeCode` を打つ (herdr-app の中の claude の
  会話から `dotfiles apply` を流すと、その会話の claude が動いているので入れ替えられない)
- 置き場所を native の installer の置き場所 (`%USERPROFILE%\.local\bin`・`%USERPROFILE%\.local\share\claude`) にしない。claude は winget などの package
  manager の置き場所でなければ、どこに置いても自分を native の install と読み (`claude doctor` の `Running: native`)、自動更新で `%USERPROFILE%\.local` の
  下に新しい版を入れて、固定した版から外れる。dotfiles は、runner の手順 `claude-env` が `%USERPROFILE%\.claude\settings.json` の `env` に
  `DISABLE_AUTOUPDATER=1` (裏の自動更新を止める)・`DISABLE_INSTALLATION_CHECKS=1` (native の置き場所の警告と `claude install` を勧める文を出さない)・
  `FORCE_AUTOUPDATE_PLUGINS=1` (`DISABLE_AUTOUPDATER` が一緒に止める plugin の自動更新は続ける) を書いて止める (Linux も同じ値。
  [`nix/README.md`「`claude` は Nix の package で入れる」](../nix/README.md#claude-は-nix-の-package-で入れる))。`claude doctor` の `Auto-updates` が
  `disabled (set by env: DISABLE_AUTOUPDATER)` になる。`-Check` の「自動更新」の行がそれを見て、止まっていなければ ⚠ と、`dotfiles apply --steps claude-env`
  を流す ※ を出す (`DISABLE_UPDATES` でも止まっているとみなす)
- `claude update`・`claude install` は打たない (手で打つと、native の版を `%USERPROFILE%\.local` に入れる)。版は `releases.json` を上げる PR で上げる
- 入っているものは、`-Check` のたびに `claude.exe` の署名と `claude --version` を見る。署名が合わない・版が読めなければ、版によらず入れ直す (署名の合わない exe は動かさず、`--version` も打たない)
- PATH で別の claude (native の installer・`claude install`・`claude update` の `%USERPROFILE%\.local\bin\claude.exe`・npm の global の `claude.cmd`) が先に
  引かれると、`-Check` の「PATH の claude」が ⚠ になる。揃える手順では直らないので、その claude を外す: native なら `%USERPROFILE%\.local\bin\claude.exe` と
  `%USERPROFILE%\.local\share\claude` を消し、npm なら `npm uninstall -g @anthropic-ai/claude-code` (公式の uninstall の手順)

### 前に winget で入れた Claude Code

前の `Install-ClaudeCode` が winget で入れた `Anthropic.ClaudeCode` の portable (winget の記録 (アプリと機能の行) と
`%LOCALAPPDATA%\Microsoft\WinGet\Packages\Anthropic.ClaudeCode_Microsoft.Winget.Source_8wekyb3d8bbwe\claude.exe`・`WinGet\Links\claude.exe`) があれば、
`Install-ClaudeCode` は新しい置き場所に入れた後に、`winget pin remove --id Anthropic.ClaudeCode --exact` で pin を外し、
`winget uninstall --id Anthropic.ClaudeCode --exact --source winget --silent` で外す (`-Check` の「winget の claude」の行)。前の `Install-ClaudeCode` は
ユーザーの PATH に何も足していないので、抜く行は無い (winget が足した `WinGet\Links` は、ほかの portable の道具と共有なので触らない)。

- winget は昇格せずに打つ (UAC の確認は出ない)。winget 1.30 は、昇格した会話から user スコープの portable を外すのを `0x8A15007D` で断るので、
  昇格した会話では外さずに ※ で知らせる (昇格していない PowerShell で打ち直す)
- 前の claude が動いている (前の版で開いた Claude Code の会話が残っている) と外せないので、会話を閉じてから打ち直す。winget が無ければ外せないと知らせる
- winget の記録が無いのに置き場所か `WinGet\Links\claude.exe` が残っていれば (手で消しかけたなど)、`Install-ClaudeCode` は消さずに ※ で知らせる。中身を
  見て、要らなければ消す
- 移る間 (新しい置き場所に入れたが、前の winget のものをまだ外せない間) は、PATH で前の winget の `claude.exe` が先に引かれることがある (`-Check` の
  「PATH の claude」が「前に winget で入れたもの」になる)。外し終われば、新しく開く PowerShell から新しい置き場所の `claude.exe` が引かれる

### Claude Code の新しい版が出たとき

固定した版より新しい版が出て 7 日たつと、runner の `pin-updates` が知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ)。出た日は
GitHub の release が出た日で、tag が `v<X.Y.Z>` (後ろの付かない形) の release だけを、新しく作った順の 100 件から数える)。依存の更新の skill の候補
(`nix/scripts/windows-pin-updates.sh`) にも出る。Claude Code はほぼ毎日版を出すので、知らせはよく出る。

GitHub Actions の `claude-code-version` は、固定した版を変える PR と merge の後の main で、書いた版の release の asset の digest と、`SHASUMS256.txt` の
署名 (`SHASUMS256.txt.sig` を、`nix/pkgs/claude-code/release-key.asc` の鍵 (Anthropic Claude Code Release Signing。指紋
`31DD DE24 DDFA B679 F42D 7BD2 BAA9 29FF 1A7E CACE`) で `gpgv` が確かめる) と行が `releases.json` の sha256 と同じかを確かめる
(`nix/scripts/check-claude-code-version.sh --pinned-only`。違う・署名が合わないと落ちる。新しい版があっても落ちない)。上げる PR で「違う」と落ちたら、
先に、書いた値の写し間違いを見る。写し間違いでなければ、公開の後で差し替えられているかもしれないので、固定した値を今の値に書き換えずにわけを確かめる。

- 2.1.354 は、出てから 7 日たつ前 (2026-12-21 公開) に固定した。Opus 5.6 (`claude-opus-5-6`) を使うために、ユーザーが決めた 1 回だけの例外。次の版からは、
  ほかと同じく出て 7 日たってから上げる (2026-12-22 に出た 2.1.355 は、7 日たつと知らせが出る)

上げるとき:

1. release notes (GitHub の release か、Claude Code の CHANGELOG) で、Windows・PowerShell tool・設定・自動更新・インストールの置き場所に触る変更が無いかを見る
2. `nix/pkgs/claude-code/releases.json` の `version` と 5 つの target (`darwin-arm64`・`linux-arm64`・`linux-x64`・`win32-arm64`・`win32-x64`) の
   `sha256` を新しい版 (公開から 7 日たったもの) にする。sha256 は、手元で `nix/scripts/check-claude-code-version.sh` を流し、7 日たったいちばん新しい版に
   ついて出る値を写す (その版の `SHASUMS256.txt` の署名を確かめたときだけ出す。gpg と gpgv が無ければ
   `nix shell --inputs-from ./nix nixpkgs#gnupg --command nix/scripts/check-claude-code-version.sh`。手で落とした `SHASUMS256.txt` から写すときは、
   `gpgv --keyring <release-key.asc を gpg --dearmor したもの> SHASUMS256.txt.sig SHASUMS256.txt` の `VALIDSIG` の指紋が上と同じかを確かめる)
3. 上の道具の表の版を直し、`claude-code/Install-ClaudeCode.Tests.ps1` を流して PR を出す (`claude-code-version` が書いた sha256 と署名を確かめ、nix の CI が
   Linux と macOS の package を作って `claude --version` と (Linux では) 自動更新が止まることを照らす。手元なら `nix build --no-link ./nix#checks.x86_64-linux.claude-code-test`)
4. merge したら、Windows で Claude Code の会話を全部閉じ、昇格していない PowerShell で `dotfiles --self-update apply` を流す (clone を進めてから流す)。
   止まったら `Install-ClaudeCode`。Linux と macOS は `~/dotfiles/setup --self-update --update`
5. `Install-ClaudeCode -Check` が「揃っている」になり、新しい PowerShell で `claude --version` が新しい版を出し、`claude doctor` の `Auto-updates` が
   `disabled (set by env: DISABLE_AUTOUPDATER)` のままかを確かめる
6. 新しい版で選べるモデル (会話の `/model`) と `--effort` の値 (`claude --help`) を確かめ、agent-selector の選択肢・既定と違えば直す
   (nix/README.md の「[モデルの選択肢と既定を直す](../nix/README.md#モデルの選択肢と既定を直す)」。release notes で先に分かれば、2. の PR に入れてもよい。
   Windows と Linux・macOS の claude は同じ版 (`nix/pkgs/claude-code/releases.json`) なので、一覧はその版の 1 つで見る)

- 署名の鍵が替わったら (`claude-code-version` が鍵の指紋の違い・署名の不一致で落ちる)、Claude Code の docs (setup の「Binary integrity and code
  signing」) の新しい指紋と `https://downloads.claude.ai/keys/claude-code.asc` の鍵を照らしてから、`release-key.asc` と script の指紋を替える PR を出す
  (黙って替えない)
- Windows の exe の署名の発行先・発行元が替わったら (`Install-ClaudeCode` が「発行先が … でない」などで入れずに止まる。前の版のまま)、新しい証明書を
  `Get-AuthenticodeSignature` で見て、Anthropic のものと確かめてから `Install-ClaudeCode.ps1` の照らし方を直す

見送るとき: `nix/pkgs/claude-code/skipped-versions.txt` に「版 理由」を 1 行足して commit する。版を戻すときは `releases.json` を前の版と sha256 にすれば、
runner が下げる (Linux も次の switch で戻る)。

### Install-ClaudeCode.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する。Windows PowerShell 5.1 と PowerShell 7 の両方で動く書き方にする
- 形は `codex/Install-Codex.ps1` と同じ (共通の枠 `WingetPortable.ps1` は使わない)。副作用の無い関数 (固定した版のファイル・署名・することの決め方・
  PATH の比べ方と足し方・PATH で引かれる claude の種類・前の winget のものの見分け・自動更新を止めているか・直すことと終了コード・状態の表と締めの行) と、
  落とす・入れる・PATH・前の winget のものを外す口を偽物に差し替えた流れと、展開した zip の確かめと、置き場所の入れ替え (一時ディレクトリの本物の
  フォルダで) は `claude-code/Install-ClaudeCode.Tests.ps1` で確かめる。昇格する道と遠くの script を流す道を足さない (試験が `RunAs`・`irm`・`iex` の
  無いことを確かめる)。Linux の pwsh で流す:

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/claude-code/Install-ClaudeCode.Tests.ps1
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`Claude Code (GitHub の release の zip、`) と、締めの行の文言
  (`→ Install-ClaudeCode で入れる`・`→ Install-ClaudeCode で揃える`・`→ ※ の手順で直す`) と印 (`昇格した PowerShell では winget が前の Claude Code (Anthropic.ClaudeCode) を外せない`・
  `前に winget で入れた Claude Code の残りがある`・`Claude Code の自動更新が止まっていない`・`PATH で dotfiles の claude より先に別の claude が引かれる`) で
  分かれる。変えるときは向こうも直す (runner の試験が ps1 の字を突き合わせる)
- 落とす・展開する・署名・PATH・レジストリ・プロセス・winget に触る本物の部分は、実機で `-Check` と、置き場所を一時ディレクトリに向けた本番
  (`-InstallDir`) を打って確かめる

## ghq・fzf

`ghq/Install-Ghq.ps1` と `fzf/Install-Fzf.ps1` は、PowerShell の [cdrepo](#cdrepo-ghq-の-repo-を選んで移る) が使う ghq (repo の clone を決まった木に
並べる CLI) と fzf (行を絞り込んで選ぶ CLI) を winget で入れ、版を `-Version` の既定値の 1 か所で固定する (dotfiles-private の ADR 092
(`docs/adr/092_win_cdrepo_ghq_fzf_*`))。どちらも [winget の portable の道具](#winget-の-portable-の道具) の共通の枠で揃える (zip の中の portable。管理者は
要らない。常駐も UAC も無いので、版のずれも揃える)。
WSL・Linux の ghq と fzf は別に home-manager (`nix/home/modules/packages.nix`) が入れる。

| 道具 | winget の ID | 固定した版 (`-Version` の既定値) | 置き場所 (`%LOCALAPPDATA%\Microsoft\WinGet\Packages\` の下) |
| --- | --- | --- | --- |
| ghq | `x-motemen.ghq` | `1.12.0` | `x-motemen.ghq_Microsoft.Winget.Source_8wekyb3d8bbwe\ghq_windows_amd64\ghq.exe` (zip の中のディレクトリの下) |
| fzf | `junegunn.fzf` | `0.75.0` | `junegunn.fzf_Microsoft.Winget.Source_8wekyb3d8bbwe\fzf.exe` |

- 入れて揃えるのは Windows の runner の手順 `ghq`・`fzf` (order 97。Windows にしか無い手順)。minimum の基本の道具の CLI で、
  Linux もどのグループでも入れるので、道具の switch は持たない (どのホストでもいつも on)
- ghq の設定 (git config の `ghq.*`) と fzf の設定 (環境変数 `FZF_DEFAULT_OPTS` など) は dotfiles では扱わない。ghq の root は既定の
  `%USERPROFILE%\ghq` で、bootstrap が clone する所と同じ
- 入れた後は、新しい PowerShell を開くと使える (winget がユーザーの PATH に足すのは、これから開く PowerShell の分)
- 消すなら PowerShell で `winget pin remove --id <ID> --exact` の後に `winget uninstall --id <ID> --exact` を打つ (runner の手順はいつも on なので、
  次の `dotfiles apply` で入れ直す)

| 打つもの | すること |
| --- | --- |
| `Install-Ghq -Check`・`Install-Fzf -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、差があれば 1、入っていなければ 3 (fzf は、MSI の fzf が入っていれば 1。どちらも、昇格した PowerShell で winget を打てなければ 1) |
| `Install-Ghq`・`Install-Fzf` (PowerShell) | 揃える (入れる・入れ替える (上げる・下げる)・pin を足す) |
| `dotfiles apply --steps ghq,fzf` (PowerShell) | runner の手順で揃える (入っていなければ入れ、版か pin がずれていれば揃える。PATH のずれと MSI の fzf は知らせるだけ) |
| `nix/scripts/check-winget-version.sh ghq`・`fzf` (WSL・CI) | 固定した版を winget の版の一覧と比べ、新しい版があれば知らせる ([後述](#ghqfzf-の新しい版が出たとき))。GitHub Actions の `winget-versions` は、PR で固定した版が winget にあるかだけを確かめる (`--pinned-only`) |

揃えるときにすることは [ntn](#ntn) と同じ (取得を確かめてから外して入れ、pin を足し、読み直す)。違うところ:

- 入れる・取得を確かめるときは `--installer-type portable` で portable を名指しする。winget の `junegunn.fzf` は 0.75.0 から portable の zip と
  machine スコープの MSI (`%ProgramFiles%\fzf\bin`。UAC が要る) を並べ、名指ししないと winget は MSI を選ぶ。ghq の manifest は今は portable
  だけだが、MSI が足されても portable のままにするため同じく付ける
- MSI の fzf (手で `winget install junegunn.fzf` を打つと入る) が入っていると、portable と二重になり、winget の install と pin がどちらを指すかが
  決まらない。そのため `Install-Fzf` は何も入れずに止まり、`-Check` は 1 を返して外し方を出す (runner は知らせるだけ)。PowerShell で
  `winget uninstall --id junegunn.fzf --exact --scope machine` を打って外し (UAC の確認が出る)、`Install-Fzf` か `dotfiles apply --steps fzf` を
  打ち直す
- 入れ替えるときに置き場所の exe が動いている (別の端末の cdrepo の選ぶ画面・`ghq get` など) と、置き換えられないので何も変えずに止まり、
  PID とコマンドラインを出す。終わらせてから打ち直す
- PATH で別の ghq・fzf (scoop・`go install` のものなど) が先に引かれると、`-Check` の「PATH の ghq」「PATH の fzf」が ⚠ になる。揃える手順では
  直らないので、※ の行の手順でその置き場所を外す
- winget が portable の置き場所をユーザーの PATH に足すマシンと、`%LOCALAPPDATA%\Microsoft\WinGet\Links` に symlink を置くマシン (開発者
  モードなど) がある (ntn と同じく、どちらも winget のものとして読む)。fzf の 0.75.0 の release notes によると、Links の symlink は管理者の SSH の
  会話からは辿れない (PATH に足すマシンでは当たらない)

### ghq・fzf の新しい版が出たとき

固定した版より新しい版が winget に載って 7 日たつと、runner の `pin-updates` が知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。
出た日は winget-pkgs に載った日 (どちらも GitHub に release を出すが、winget に載らない版がある (ghq は 1.9.x・1.10.0・1.11.x、fzf は
0.65.2・0.66.1) ので、GitHub とは比べない)。手で確かめる script と見送りの一覧は [winget の新しい版を確かめる](#winget-の新しい版を確かめる)。

上げるとき:

1. release notes で、cdrepo が使うもの (`ghq list`・`ghq root` の出力、fzf の `-1`・`+m` と選ぶ画面) と Windows に触る変更が無いかを見る。fzf は
   winget の manifest にまだ portable の zip があるか (`winget show --id junegunn.fzf --version <版> --installer-type portable`) も見る
2. `win/pins.json` の `tools.ghq.version`・`tools.fzf.version` と、上の道具の表の版を新しい版にし、`Install-Ghq.Tests.ps1`・
   `Install-Fzf.Tests.ps1` を流して PR を出す (`winget-versions` が、書いた版が winget にあるかを確かめる)
3. merge したら、Windows で `dotfiles --self-update apply` (clone を進めてから流す。`--steps ghq,fzf` で絞れる) を流す (runner が揃える)。exe が動いていて止まったら、
   終わらせてから `Install-Ghq`・`Install-Fzf`
4. `-Check` が「揃っている」になり、`ghq --version`・`fzf --version` が新しい版を出すことを確かめる

見送るとき: `ghq/skipped-versions.txt`・`fzf/skipped-versions.txt` に「版 理由」を 1 行足して commit する。版を戻すときは `-Version` を前の版に
すれば、runner が下げる。

### Install-Ghq.ps1・Install-Fzf.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 入口は道具の表 (`Get-GhqTool`・`Get-FzfTool`) だけを持ち、流れは共通の枠 ([WingetPortable.ps1 を書くときの注意](#wingetportableps1-を書くときの注意))
- 表の値 (版の拾い方・exe の置き場所・fzf の MSI) と、表を渡した流れは `ghq/Install-Ghq.Tests.ps1`・`fzf/Install-Fzf.Tests.ps1` で確かめる (Linux の pwsh):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/ghq/Install-Ghq.Tests.ps1
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/fzf/Install-Fzf.Tests.ps1
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`ghq (winget の x-motemen.ghq`・`fzf (winget の junegunn.fzf`) と、
  締めの行の文言 (`→ Install-Ghq で入れる`・`→ Install-Ghq で揃える`・`→ ※ の手順で直す`・`昇格した PowerShell では winget が ghq を入れない`。fzf は
  `MSI の fzf (machine スコープ) が入っている` も) で分かれる。字は共通の枠が組む。変えるときは向こうも直す (runner の試験が
  入口と枠の字を突き合わせる)
- winget やプロセスに触る本物の部分は、実機で `-Check` と本番を打って確かめる

## mise

`mise/Install-Mise.ps1` は、mise (言語のランタイムと道具の版を `mise.toml` で決めて入れる CLI。`jdx/mise`) を、winget の `jdx.mise` の
portable で固定した版に揃える。Linux では mise は基本の道具 (home-manager が入れる) で、言語のランタイムは mise で入れる (dotfiles-private の
ADR 001 の決定 6)。Windows には Nix が無いので、repo や script に閉じた依存 (python と uv など) は mise で用意する (設計は dotfiles-private の
`docs/superpowers/specs/2026-12-14-win-mise-design.md`)。入れて揃えるのは runner の手順 `mise` (いつも)。bottom・go・jq・node は mise のグローバルの設定で、
固定した版で入れる ([mise で入れる道具](#mise-で入れる道具))。

| 道具 | winget の ID | 固定した版 | 置き場所 |
| --- | --- | --- | --- |
| mise | `jdx.mise` (zip の中の portable。`mise\bin\mise.exe` と、shims の型の `mise-shim.exe`) | `2026.12.0` | `%LOCALAPPDATA%\Microsoft\WinGet\Packages\jdx.mise_Microsoft.Winget.Source_8wekyb3d8bbwe\mise\bin` (winget がユーザーの PATH に足すか、`WinGet\Links` に symlink を置く。[PATH の形](#path-の形)) |

- winget の manifest は依存に VCRedist (`Microsoft.VCRedist.2015+.x64`。machine スコープで、入っていなければ UAC の確認が出る) を書くが、
  `mise.exe`・`mise-shim.exe` は VC++ のランタイム (`vcruntime140.dll`) を読まない (Windows に入っている UCRT だけを読む) ので、
  `--skip-dependencies` で入れない。UAC は出ない (昇格した PowerShell では winget が入れないので、普通の PowerShell で流す。
  [昇格した PowerShell では入れない](#昇格した-powershell-では入れない))
- 版は dotfiles が固定し、新しい版は runner の `pin-updates` が知らせる。`mise self-update` は使わない (上げても、次の `dotfiles apply` が固定した版に
  戻す)。mise 自身の新しい版の知らせ (`mise --version`・`mise doctor` の update の行) は、mise の設定で出さない ([mise の設定](#mise-の設定))

| 打つもの | すること |
| --- | --- |
| `Install-Mise -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、差があれば 1、入っていなければ 3 (昇格した PowerShell で winget を打てなければ 1) |
| `Install-Mise` (PowerShell。昇格していないもの) | 揃える (入れる・入れ替える (上げる・下げる)・pin を足す) |
| `dotfiles apply --steps mise,mise-shims-path,mise-tools` (PowerShell) | runner の手順で揃える (入っていなければ入れ、版か pin がずれていれば揃え、shims の置き場をユーザーの PATH の頭に置き、[mise で入れる道具](#mise-で入れる道具) を入れる。PATH の mise のずれは知らせるだけ) |
| `nix/scripts/check-winget-version.sh mise` (WSL・CI) | 固定した版を winget の版の一覧と比べ、新しい版があれば知らせる ([後述](#mise-の新しい版が出たとき))。GitHub Actions の `winget-versions` は、PR で固定した版が winget にあるかだけを確かめる (`--pinned-only`) |

揃えるときにすることは [ntn](#ntn) と同じ (取得を確かめてから外して入れ、pin を足し、読み直す)。入れ替えるときに置き場所の `mise.exe` が動いている
(`mise install`・`mise exec` と、shims から起こした python などの下で動く `mise x`) と、置き換えられないので何も変えずに止まり、PID とコマンドラインを
出す。終わらせてから打ち直す。

### shims の置き場

mise は道具を入れると、shims の置き場 (`%LOCALAPPDATA%\mise\shims`) に `<道具>.exe` (`mise-shim.exe` の写し。mise の `windows_shim_mode` の
既定の `exe`) を作る。shim は PATH の `mise` に `mise x -- <道具>` を打たせ、今のディレクトリの `mise.toml` が決めた版の道具を起こす。runner の手順
`mise-shims-path` が、この置き場をユーザーの PATH の頭 (最初の要素) に置く。

- `mise activate` は PowerShell の `$PROFILE` に足さない。activate の hook は対話のシェルの prompt で動くので、Claude Code の Bash tool
  (Git Bash) のような対話でないシェルには効かない。PATH の shims なら、PowerShell・Git Bash・cmd・ほかのプログラムのどれからでも同じに引け、
  prompt のたびに `mise hook-env` を起こさずに済む。`mise.toml` の `[env]` は、shims と `mise exec` から起こした道具に効く。対話の PowerShell の
  端末そのものに入れたいときは、その端末で `mise activate pwsh | Out-String | Invoke-Expression` を打つ
- 頭に置くのは、ユーザーの PATH にある WindowsApps (`%LOCALAPPDATA%\Microsoft\WindowsApps`) の `python.exe`・`python3.exe` (Microsoft Store の
  入口。Python が入っていないと Store を開くか「Python was not found」を出す) より前でないと、mise の python が引けないため (末尾に置くと、
  `mise.toml` のあるディレクトリでも Store の入口が引かれる)
- `mise.toml` に版の無いディレクトリでは、shim は PATH の後ろの同じ名前のコマンドを起こす (後ろにも無ければ `No version is set for shim` で
  止まる)。頭に置いても、mise で入れていないほかの道具は隠さない。PC 全体の PATH (`C:\Program Files\nodejs` など) はユーザーの PATH より前に
  引かれるので、そこにある同じ名前のコマンドは shims より先に引かれる (そのときは `mise exec -- <道具>` で打つ)
- 置き場は mise と同じ決め方: 環境変数 `MISE_DATA_DIR`、無ければ `XDG_DATA_HOME` の下の `mise`、無ければ `%LOCALAPPDATA%\mise` の下の `shims`
- PATH は新しく開く端末から効く。開いている端末と、動いている herdr-app・Claude Code には効かないので、足した後は開き直す (herdr-app の中の
  端末なら herdr-app を上げ直してから)

### mise の設定

`mise/dotfiles-settings.toml` を `%USERPROFILE%\.config\mise\conf.d\dotfiles-settings.toml` に配る (manifest。手順 `files`)。mise は
`%USERPROFILE%\.config\mise\` (Windows でも `XDG_CONFIG_HOME` の既定の `~/.config`) の `config.toml` と `conf.d\*.toml` を読み、`conf.d` は
`config.toml` より弱い。

| 設定 | 値 | わけ |
| --- | --- | --- |
| `minimum_release_age` | `9d` | 出てから 9 日たっていない版を入れない (`mise.toml` の `python = "3.12"` や `uv = "latest"` の解決にも効く)。Linux の既定 (`dotfiles.mise.minimumReleaseAge`) と同じ |
| `lockfile` | `true` | `mise.toml` の隣の `mise.lock` を読み書きする (`mise install` が書く。ほかの OS の成果物も落として checksum を確かめる)。Linux と同じ |
| `fetch_remote_versions_timeout` | `14d` | 版の一覧を引く問い合わせの時間切れ。Linux と同じ |
| `disable_update_warning` | `true` | Windows の mise は dotfiles が版を固定して揃えるので、mise 自身の新しい版の知らせを出さない (Windows だけ) |

- Linux と同じ 3 つの値は、runner の試験 (`real_repo_mise_settings_match_linux`) が `nix/scripts/bootstrap-mise.sh` と `nix/home/options.nix` と
  突き合わせる。Linux の値を変えたら、このファイルも同じ PR で変える
- このマシンだけ値を変えるなら `mise settings set <名前> <値>` で `config.toml` に書く (そちらが勝ち、`mise settings unset <名前>` でこのファイルの
  値に戻る)。このファイルを書き換えると、次の `dotfiles apply` が衝突として知らせる
- Linux の期間を区切った猶予の上書き (`dotfiles.mise.releaseAgeOverrides`) は、Windows には無い

### mise.toml で Python の道具を動かす

repo やディレクトリに `mise.toml` を置き、版を決める:

```toml
[tools]
python = "3.12"
uv = "latest"
```

```powershell
mise install         # mise.toml の版を入れる (shims もここで作り、mise.lock を書く)
mise exec -- python -V   # mise.toml の版で打つ (shims を通さない)
python -V            # shims (ユーザーの PATH の頭) から同じ版が引ける。Git Bash からも同じ
uv venv              # uv も mise.toml の版。uv は mise の python を見つけて .venv を作る
```

- `"latest"` や `"3.12"` は、`minimum_release_age` を過ぎた版の中の最新になる
- 道具の置き場は `%LOCALAPPDATA%\mise\installs\<道具>\<版>` (python は python-build-standalone の build)
- 全体で使う道具は、dotfiles が `mise/dotfiles-tools.toml` で決めるもの (bottom・go・jq・node) だけを入れる ([mise で入れる道具](#mise-で入れる道具))。
  Linux の setup が mise で入れるほかの道具 (agy など) は、Windows では入れないか、winget・bootstrap が入れる

### mise で入れる道具

`mise/dotfiles-tools.toml` を `%USERPROFILE%\.config\mise\conf.d\dotfiles-tools.toml` に配り (manifest。手順 `files`)、runner の手順
`mise-tools` (order 98。いつも on、`minimum` 含む全グループ) が、その `[tools]` の道具を固定した版で入れる。今は bottom (リソースモニタ。コマンド名は
`btm`。Linux と同じく全グループで入れる)・go (ちょっとした script を `go run` で流す。cgo を使わなければ MSVC も Windows SDK も要らない)・jq (JSON を読む・組む。Git for Windows は同梱しない。Linux と同じく全グループで入れる)・node (Node.js LTS。UAC なし・版固定・9 日猶予付きで入れ、Antigravity (`agy`) の `/browser` の `npx` にも使う)。
仕組みの設計は dotfiles-private の `docs/superpowers/specs/2026-12-16-win-go-mise-design.md`。

| 道具 | 版を書く所 | 入る所 |
| --- | --- | --- |
| bottom (`btm`) | `mise/dotfiles-tools.toml` の `bottom` | `%LOCALAPPDATA%\mise\installs\bottom\<版>` (shims の `btm.exe` から引ける) |
| go | `mise/dotfiles-tools.toml` の `go` | `%LOCALAPPDATA%\mise\installs\go\<版>` (shims の `go.exe`・`gofmt.exe` から引ける) |
| jq | `mise/dotfiles-tools.toml` の `jq` | `%LOCALAPPDATA%\mise\installs\jq\<版>` (shims の `jq.exe` から引ける)。出力の改行は CRLF で、Git Bash の `read`・`mapfile` や 2 行以上の `$(…)` で受けると `\r` が残る (`jq -b` なら LF になる) |
| node (`node`・`npm`・`npx`) | `mise/dotfiles-tools.toml` の `node` | `%LOCALAPPDATA%\mise\installs\node\<版>` (shims の `node.exe`・`npm.cmd`・`npx.cmd` から引ける) |

- mise は conf.d の `[tools]` もグローバルの設定として読む (mise.toml の無いディレクトリでは、この版になる)。`mise install` は conf.d の
  ファイルに lock (`mise.lock`) を書かない
- 版は全部の桁まで書く (`1.27` や `latest` は mise が入れる版を決めるので、版がずれたかを確かめられない。手順は読まずに ⚠ で止まる)。Linux の
  setup は go・node を版を書かずに `mise use -g` で入れ (入っている版のまま。上げるのは `mise up go node`)、bottom・jq は Nix で入れるので、版は Linux とは揃えない
- `mise-tools` がすること: 道具ごとに `mise where <道具>@<版>` で入っているかを見て、無ければ apply で `mise install <道具>@<版>` を打ち、読み直して確かめる。
  mise は `%USERPROFILE%` で起こす (clone などの `mise.toml` を読まない)。同じ apply で手順 `mise` が mise を入れた直後で PATH に無ければ、
  winget の置き場 (`%LOCALAPPDATA%\Microsoft\WinGet\Packages\jdx.mise_…\mise\bin\mise.exe`) を見る
- 知らせるだけのこと (行の ※。直すことに数えない):
  - mise のグローバルの設定 (`mise ls --global --json`) で道具の版が固定した版でない。`mise use -g <道具>@<版>` で `config.toml` に書いた版が勝って
    いる (このマシンだけ別の版にするなら、それでよい)・`dotfiles-tools.toml` がまだ置かれていない (手順 `files` が置く)
  - PATH で mise の shims (`%LOCALAPPDATA%\mise\shims`) や installs 以外の実行ファイルが優先されている (Windows では Machine PATH の旧 winget 版 `C:\Program Files\nodejs\node.exe` 等が User PATH の shims より先に評価される)。`node` については `winget uninstall --id OpenJS.NodeJS.LTS --exact` 等の移行手順 (`migrations/20261227-win-nodejs-to-mise.md`) を案内する
  - 固定した版より新しい版がある。`mise latest <道具>` で、mise の `minimum_release_age` (9d) を過ぎた版の中の最新と比べる (mise は版の
    出た日を知っていて、猶予の中の版を隠す)。runner の `pin-updates` と `nix/scripts/windows-pin-updates.sh` (依存の更新の skill の口) には
    入れていない
- `go install` で入れた道具: mise は go を起こすときに `GOBIN` を `%LOCALAPPDATA%\mise\installs\go\<版>\bin` (go の版ごとの置き場) にするので、
  そこに入る。shims は `mise reshim` で作る。go の版を上げると、入れた道具は新しい版の置き場に無いので、入れ直す
- 前の版は、版を上げても消えずに残る。消すなら `mise prune` (どの設定からも指されていない版を消す。ほかの `mise.toml` が使う版は残る)

上げるとき:

1. Windows で `mise latest <道具>` を打ち、猶予を過ぎた版の中の最新を見る (`mise ls-remote <道具>` に版の一覧)。release notes
   (bottom は `https://github.com/ClementTsang/bottom/releases`、go は `https://go.dev/doc/devel/release`、jq は `https://github.com/jqlang/jq/releases`、node は `https://nodejs.org/en/about/previous-releases`) を見る
2. `mise/dotfiles-tools.toml` の版を書き換えて PR を出す
3. merge したら、Windows で `dotfiles --self-update apply` (`--steps files,mise-tools` で絞れる) を流し、`btm --version`・`go version`・`jq --version`・`node -v` などが新しい版を出すことを確かめる

### mise の新しい版が出たとき

固定した版より新しい版が winget に載って 7 日たつと、runner の `pin-updates` が知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。出た日は
winget-pkgs に載った日 (GitHub (`jdx/mise`) の release には winget に載らない版 (2026.11.16 など) と、数日遅れて載る版があるので、GitHub とは
比べない)。手で確かめる script と見送りの一覧は [winget の新しい版を確かめる](#winget-の新しい版を確かめる)。

上げるとき:

1. release notes で、Windows の shims (`mise-shim.exe`・`windows_shim_mode`)・`mise.lock` の形・[mise の設定](#mise-の設定)の名前に触る変更が
   無いかを見る。winget の manifest の zip の中の形 (`mise\bin\mise.exe`・`mise-shim.exe`) と依存も見る (`winget show --id jdx.mise --version <版>`)。
   依存に VCRedist のほかのものが足されたら、入れずに済むかを確かめる
2. `win/pins.json` の `tools.mise.version` と、上の道具の表の版を新しい版にし、`Install-Mise.Tests.ps1` を流して PR を出す
   (`winget-versions` が、書いた版が winget にあるかを確かめる)
3. merge したら、Windows で `dotfiles --self-update apply` (clone を進めてから流す。`--steps mise` で絞れる) を流す (runner が揃える)。mise が
   動いていて止まったら、終わらせてから `Install-Mise`
4. `Install-Mise -Check` が「揃っている」になり、`mise --version` が新しい版を出すことを確かめる。shims は、次の `mise install`・`mise reshim` で
   新しい版の `mise-shim.exe` から作り直される (前の shims もそのまま動く)

見送るとき: `mise/skipped-versions.txt` に「版 理由」を 1 行足して commit する。版を戻すときは `-Version` を前の版にすれば、runner が下げる。

### Install-Mise.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 入口は道具の表 (`Get-MiseTool`) だけを持ち、流れは共通の枠 ([WingetPortable.ps1 を書くときの注意](#wingetportableps1-を書くときの注意))
- 表の値 (版の拾い方・exe の置き場所・依存を入れない引数) と、表を渡した流れは `mise/Install-Mise.Tests.ps1` で確かめる (Linux の pwsh):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/mise/Install-Mise.Tests.ps1
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`mise (winget の jdx.mise`) と、締めの行の文言 (`→ Install-Mise で入れる`・
  `→ Install-Mise で揃える`・`→ ※ の手順で直す`・`昇格した PowerShell では winget が mise を入れない`) で分かれる。字は共通の枠が組む。変えるときは
  向こうも直す (runner の試験が入口と枠の字を突き合わせる)
- winget やプロセスに触る本物の部分は、実機で `-Check` と本番を打って確かめる

## Tailscale

`tailscale/Install-Tailscale.ps1` は、Tailscale (VPN。Windows を tailnet に参加させる) を winget の `Tailscale.Tailscale` (machine スコープの
MSI。入れる・上げるときは Windows のデスクトップに UAC の確認と、進み具合の小さな窓が出る) で入れ、版を `-Version` の既定値 (今は `1.106.4`)
の 1 か所で固定する (dotfiles-private の ADR 069 (`docs/adr/069_win_tailscale_*`))。固定した版は新しく入れるときの版で、入れた後の更新は
Tailscale の自動更新に任せる ([Tailscale を入れる](#tailscale-を入れる-winget))。

- 入れるのは runner の手順 `tailscale` で、ホストの値の `[tools] windowsTailscale = true` のマシンだけ。tailnet にログインして使う VPN の道具で、
  既定はグループ all だけ true (minimum では入れるホストが書く。[ホストの値](#ホストの値))。入れるホストは、dotfiles-private の
  `win/hosts/<ユーザー>@<PC>.toml` に書く:

  ```toml
  [tools]
  windowsTailscale = true
  ```

- false に戻しても runner は消さない (見なくなるだけ)。消すなら PowerShell で `winget pin remove --id Tailscale.Tailscale --exact` の後に
  `winget uninstall --id Tailscale.Tailscale --exact` を打つ (UAC の確認が出る)
- tailnet へのログイン (タスクトレイの Tailscale のアイコンからの Log in・`tailscale up`・auth key) は dotfiles では扱わない。入れた後に、
  ユーザーが手でログインする。Tailscale の設定も、無人運転のポリシー (ホストの値で選んだマシンだけ。[Tailscale の無人運転](#tailscale-の無人運転))
  のほかは扱わない
- 置き場所は `C:\Program Files\Tailscale\` (`tailscale.exe`・`tailscaled.exe`・`tailscale-ipn.exe`)。版は `tailscale.exe version` の 1 行目で読む
  (別の置き場所に入れていても、PATH で引ければ読む)

### Tailscale を入れる (winget)

| 打つもの | すること |
| --- | --- |
| `Install-Tailscale -Check` (PowerShell) | 差を出すだけ。揃っていれば (入っている版の方が新しいときも) 終了コード 0、差があれば 1、入っていなければ 3 |
| `Install-Tailscale` (PowerShell) | 揃える (入れる・古ければ上げる・pin を足す)。入っている版の方が新しければ下げない。入れる・上げるときは UAC の確認が出る |
| `dotfiles apply` (runner の手順 `tailscale`。order 96。`windowsTailscale` のマシンだけ) | 入っていなければ入れ (UAC の確認が出る)、古ければ ⚠ で知らせる (上げはしない) |
| `nix/scripts/check-winget-version.sh tailscale` (WSL・CI) | 固定した版を winget の版の一覧と比べ、新しい版があれば知らせる ([後述](#tailscale-の新しい版が出たとき))。GitHub Actions の `winget-versions` は、PR で固定した版が winget にあるかだけを確かめる (`--pinned-only`) |

- winget の manifest は burn (exe の束) と wix (MSI) の 2 つの installer を並べるので、入れるときは `--installer-type wix` で MSI を名指しする
  (Tailscale の自動更新も MSI で上げる)
- `--silent` は付けない (winget の既定の `/passive` で、進み具合の小さな窓が出る)。per-machine の MSI は、管理者でない PowerShell から quiet
  (`--silent` → `/quiet`) で流すと UAC が出ずに落ちる ([bootstrap がすること](#bootstrap-がすること) の GitHub CLI と同じ)
- MSI は入れ終えると Tailscale の GUI を起こす (タスクトレイにアイコンが出る)。そこからログインする
- 入れた後に `winget pin add` で `winget upgrade --all` から外す。Tailscale の自動更新は止めない (pin は winget の中の印で、Tailscale の
  自動更新は自分で MSI を落として入れる)
- Tailscale は Windows で自分を更新する。既定は tailnet の管理画面の Settings → Device management の「Auto-update new devices」で決まり
  (2024-02 より後に作った tailnet は既定で on)、端末ごとには Tailscale のタスクトレイの Preferences → Automatically install updates で変えられる。
  自動更新はリリースのおよそ 1 週間後に届く。そのため、入っている版の方が新しいときは下げず、`-Check` は揃っている扱い (終了コード 0) にして
  ※ で添えるだけにする (runner も ⚠ を出さない)
- 古いとき (自動更新を切っている・repo の版を上げた) は ⚠ で知らせるが、runner は上げない (上げる間、Tailscale の接続が少しの間切れる。
  Tailscale 越しにこの PC へつないでいる接続も切れる)。自動更新を待つか、`Install-Tailscale` で上げる (upgrade は installer を名指しせず
  入っている形で上げ、`--include-pinned` を付ける。[winget の pin](#winget-の-pin))
- 入っていなくても、固定した版が winget に無い (`-Version` の書き間違いか、winget から消えた) ときは、runner は入れにいかず (UAC も出さず)、
  repo の版 (`-Version` の既定値) の直し方を出す。入っている版が読めないときは、確かめ方 (`winget list --id Tailscale.Tailscale`) を出す
- runner が待つ上限は、`-Check` が 120 秒、入れる `-IfMissing` が 600 秒。時間切れになったらそう出して先へ進む (runner は止めない)。
  入れるときに UAC の確認を押さないまま 600 秒たった場合は、⚠ で囲んで、手で打つコマンドも出す

### Tailscale の無人運転

無人運転 (Run unattended) が off の Windows では、Tailscale は、ログオンしたユーザーのタスクトレイの Tailscale がつなぐまで tailnet につながらない。
Windows を再起動するとログオンするまで tailnet から届かず、tailnet と localhost だけで受ける [sshd](#sshd) にも hc にも入れない。
`tailscale/Set-TailscaleUnattended.ps1` は、Tailscale のシステムポリシー `HKLM\SOFTWARE\Policies\Tailscale` の `UnattendedMode` (文字列) を
`always` にして、無人運転に決める (dotfiles-private の ADR 166 (`docs/adr/166_win_tailscale_unattended_*`)・ADR 186 (`docs/adr/186_win_tailscale_unattended_default_true_*`))。`tailscale up --unattended` は、
ほかの flag も全部打ち直すことになるので使わない。

- 書くのは runner の手順 `tailscale-unattended` (order 98。手順 `tailscale` で入れた後) で、`[tools] windowsTailscale` が on のマシンは既定で書く (`[tailscale] unattended` の既定は true の opt-out 方式)。無人運転にしたくないホストだけ `unattended = false` を明示する:

  ```toml
  [tools]
  windowsTailscale = true

  # 無人運転にしたくないホストだけ明示する (書かなければ true)
  [tailscale]
  unattended = false
  ```

- 無人運転 (tailscaled の prefs の `ForceDaemon`) が on なら:
  - Windows を起こすとログオンの前につながり、ログオフした後もつながったまま。tailnet の上では、無人運転が on になったときに Tailscale を使っていた
    ユーザーの端末のまま (そのユーザーの tailnet のアカウントでつなぐ)。ssh はログオンの前から届く。hc は、ホストの値に `[herdr] denySshCoreStart` を
    書いた PC では、ログオンして core が起きるまでつながらない
    ([SSH からは hc の core を起こせないようにする](#ssh-からは-hc-の-core-を起こせないようにする))
  - ポリシーで `always` にすると、タスクトレイの Tailscale のメニューから「Run unattended」が消え、トレイの設定からは切り替えられない。切るときは
    ホストの値に `[tailscale] unattended = false` を書く (下の「外す」)
  - 同じ PC のほかの Windows のユーザーは、その間 Tailscale を使えない (Tailscale が「running in server mode」で断る)
- tailscaled 自身がポリシーを `ForceDaemon` に当て、`ForceDaemon` が on になると、そのときのプロファイルを覚えて、次に Windows を起こしたときから
  ログオンの前につなぐ。Windows の Tailscale は、手で書いたレジストリの値をグループ ポリシーの更新を知らされるまで読まないので、書いた・外した後に
  ps1 が `tailscale syspolicy reload` で読み直させる (Tailscale 1.106 以降は、reload が tailscaled にも届く)。**Tailscale のサービスは再起動しない
  ので、Tailscale 越しの接続 (sshd・hc) は切れない**
- 書くのは値が無いときだけ。ほかの値 (`never`・`user-decides` など。組織の管理 (グループ ポリシー・MDM) か手で書いたもの) があれば、書き換えずに
  ⚠ と ※ で知らせる
- 書いたら、書いた記録 (`%LOCALAPPDATA%\dotfiles\state\tailscale-unattended.previous.json`。書く前の値で、いつも null) を残す。外すのは、ホストの値に
  `[tailscale] unattended = false` を明示したときで、記録があって値が `always` のままのときだけ (記録も消す)。dotfiles が書いていない値 (記録の無い値。同じ PC の
  ほかのユーザーが書いた値も) は外さない
- ポリシーを外しても、無人運転そのもの (`ForceDaemon`) は on のまま残る (値が無いときは、Tailscale は今の値を変えない)。切るなら、外した後に
  タスクトレイの Tailscale のメニューで「Run unattended」を外す (ps1 が ※ で知らせる)
- 書く・外すときは UAC の確認が 1 回出る (HKLM なので、System32 の Windows PowerShell を昇格させて書く)。管理者の権限で動いていれば (昇格した端末・
  管理者の SSH の会話) 直に書き、管理者でない SSH の会話では UAC を出せないので、揃えずに ※ で知らせる (デスクトップの端末で流す)
- 表には今の無人運転 (`tailscale debug prefs` の `ForceDaemon`) も出すが、終了コードには数えない (tailnet にログインしていない・Tailscale が
  動いていないと、ポリシーがあっても on にならない)。書いた後に 10 秒待っても on にならなければ、※ で知らせる
- `windowsTailscale` を false にすると手順ごと off になり、runner はポリシーを外さない (Tailscale を消さないのと同じ)。外すなら、先に
  `[tailscale] unattended = false` で `dotfiles apply` を流してから `windowsTailscale` を外すか、管理者の PowerShell で
  `Remove-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Policies\Tailscale' -Name UnattendedMode` を打つ

| 打つもの | すること |
| --- | --- |
| `Set-TailscaleUnattended -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、差があれば 1 (dotfiles が書いていない値があって書き換えないときも 1)、レジストリを読めなければ 2 |
| `Set-TailscaleUnattended` (PowerShell) | `always` を書く (値が無いときだけ。UAC の確認が出る)。書いた後に `tailscale syspolicy reload` |
| `Set-TailscaleUnattended -Unattended unset` (PowerShell) | dotfiles が書いた `always` を外す (UAC の確認が出る) |
| `dotfiles apply` (runner の手順 `tailscale-unattended`。order 98。`windowsTailscale` のマシンだけ) | ホストの値の `[tailscale] unattended` (書かない・true は `-Unattended always`、false は `-Unattended unset`) に揃える |

確かめ方 (`dotfiles apply` で書いた後):

1. `Set-TailscaleUnattended -Check` が「ポリシー : always」「dotfiles の記録 : あり」「今の無人運転 : on」を出す (`dotfiles check` の
   `tailscale-unattended` の行は ✔)
2. `tailscale syspolicy list` の `UnattendedMode` が `always`、`tailscale debug prefs` に `"ForceDaemon": true` がある (off のときは出ない)
3. Windows を再起動し、ログオンする前に、tailnet のほかの端末から `tailscale ping <この PC>` や ssh が届く

ps1 を書くときの注意:

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (状態・表・締めの行・昇格した側の本文・`tailscale debug prefs` の読み方) と、レジストリ・昇格・`tailscale.exe` を偽物に差し替えた
  流れは `tailscale/Set-TailscaleUnattended.Tests.ps1` で確かめる。Linux の pwsh で流すので Windows には触らない (このファイルは manifest に無いので
  配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/tailscale/Set-TailscaleUnattended.Tests.ps1
  ```

- runner の `runner/src/steps/ensure.rs` は、終了コードと、状態の表の見出し (`Tailscale の無人運転のポリシー (HKLM`) と、締めの行の
  「→ Set-TailscaleUnattended で揃える」「→ ※ の手順で直す」で分かれる。変えるときは向こうも直す
- レジストリ・UAC・`tailscale.exe` に触る本物の部分は、実機で `-Check` と本番を打って確かめる

### Tailscale の新しい版が出たとき

固定した版より新しい版が winget に載って 7 日たつと、runner の `pin-updates` が知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ))。
出た日は winget-pkgs に載った日 (Tailscale は GitHub (`tailscale/tailscale`) に release を出すが、Windows の MSI を出さない版 (1.98.5・1.102.5) は
winget に載らないので、GitHub とは比べない)。手で確かめる script と見送りの一覧は [winget の新しい版を確かめる](#winget-の新しい版を確かめる)。

固定した版は新しく入れるときの版なので、上げ遅れて困るのは新しいマシンだけ (入っている Tailscale は自動更新で上がる)。

上げるとき:

1. changelog (`https://tailscale.com/changelog`) で、Windows の installer・自動更新・ログインに触る変更が無いかを見る
2. `win/pins.json` の `tools.tailscale.version` と、上の「今は」を新しい版にし、`Install-Tailscale.Tests.ps1` を流して PR を出す
   (`winget-versions` が、書いた版が winget にあるかを確かめる)
3. merge したら、各マシンで `dotfiles --self-update apply` を流す。入っているマシンでは何も変わらない (古ければ ⚠ が出るので、自動更新を待つか
   `Install-Tailscale` で上げる)

見送るとき: `tailscale/skipped-versions.txt` に「版 理由」を 1 行足して commit する。

### Install-Tailscale.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (版の読み方・探す場所・plan・winget の引数・状態の表) と、winget を偽物に差し替えた流れ (打つ winget の順・入れられない
  とき) は `tailscale/Install-Tailscale.Tests.ps1` で確かめる。Linux の pwsh で流すので Windows には触らない (このファイルは manifest に無いので
  配られない):

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/tailscale/Install-Tailscale.Tests.ps1
  ```

- winget の引数 (`Get-WingetCommands`) の install には `--installer-type wix` を付け、`--silent` と `--include-pinned` は付けない。upgrade には
  `--include-pinned` を付ける ([winget の pin](#winget-の-pin))
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し
  (`Tailscale (winget の Tailscale.Tailscale)`) と印 (`winget show --versions に無い`・`比べられない`) で分かれる。変えるときは向こうも直す
- tailnet へのログインの案内は、入れ終えたときに ps1 が 1 行出す (runner は重ねて出さない)
- winget やファイルに触る本物の部分は、実機で `-Check` と本番を打って確かめる

## Antigravity (agy)

`agy/Install-Agy.ps1` は、Google の Antigravity CLI (`agy`) を winget の `Google.AntigravityCLI` (portable zip) で入れる。版は `-Version` の既定値 (今は `1.5.24`) の 1 か所で固定する。`agy` は自動更新を止める設定キーを持たず、起動後に自分で `agy.exe` を新しい版へ置き換えるため、固定版は新しく入れるときの版とし、入っている `agy --version` が固定版より新しいときは下げずに揃っている扱いとする (dotfiles-private の ADR 127)。

- 入れるのは Windows の runner。minimum では既定で off。有効にするホストは `win/hosts/<ユーザー>@<PC>.toml` の `[tools]` に書く:

  ```toml
  [tools]
  windowsAgy = true
  windowsChrome = true   # /browser がローカルの Google Chrome (v144+) へ接続する
  ```

- `windowsAgy` は runner 側の依存 (`runnerRequires`) として `windowsChrome` を要求する (`/browser` 機能がローカルの Google Chrome (v144+) へ接続するため。`npx` を提供する Node.js は手順 `mise-tools` で全グループに常時入る)。
  `windowsChrome` は minimum では既定で off なので、minimum のホストは両方書く。off なら、runner は自動で on にせず、ホストの値を読むときに
  止まる (`dotfiles check`・`dotfiles apply`・`dotfiles list` とも、手順を流す前に終了コード 2):
  `[tools] windowsChrome が off (グループ minimum の既定) なのに、それを要る道具が on です: windowsAgy (Antigravity (agy) の /browser がローカルの Google Chrome (v144+) へ接続する)。[tools] に windowsChrome = true を書くか、その道具を false にしてください (…)`
- 設定一式 (`%USERPROFILE%\.gemini\` と `%LOCALAPPDATA%\dotfiles\bin\agy-git.exe`) と `/browser` の前提確認は runner の 11 個の手順が管理し、`windowsClaudeCode = false` のホストでも単独で動く:
  - `agy-browser` (50): `%LOCALAPPDATA%\Google\Chrome\User Data\Local State` を読み、JSON の `devtools.remote_debugging.user-enabled` が `true` かを確認する (ファイルは一切書き換えず、check・dry-run・apply いずれも同じ判定)。無効・未設定・ファイル不在・読込失敗のときは ⚠ と `[段 3: 人]` の ※ で、**Google Chrome で `chrome://inspect/#remote-debugging` にアクセスし、リモートデバッグを ON にする** 手順を案内する (`Local State` が無いときは Chrome を一度起動してからアクセスする)
  - `agy-files` (50): `AGENTS.md` (`win/agy/AGENTS.windows.md` + `nix/files/agents/INSTRUCTIONS.md` の `agy` 展開 + タスク管理節 (`devTracker` なら `INSTRUCTIONS.dev-tracker.md`、それ以外で `windowsCcPages` なら `INSTRUCTIONS.cc-pages-tracker.md`)、24,000 bytes 上限検査)・公開 skill の実体ビルド展開 (`~/.gemini/config/skills/`、`win/claude-code/skip-skills.txt`・`metadata.pjp-targets`・`pjp-t3-hub`・`!devTracker` 時の `pjp-dev-tracker`・`!(!devTracker && windowsCcPages)` 時の `pjp-cc-pages-tracker` は除外)・`config\hooks\dotfiles-agy.exe`・`%LOCALAPPDATA%\dotfiles\bin\agy-git.exe` とユーザー PATH 追加
  - `agy-skills` (50、`windowsAgy` と `privateSkills`): `agent-skills-private` (旧 `claude-skills`) の `skills/` の実体ビルド展開 (話題ごとの skill は[一覧から外す](../nix/README.md#agy-antigravity-の一覧)) と、`rules/*.md` の条件展開＋Antigravity frontmatter 変換 (`paths:` → `trigger: glob` + クォート付き `globs:` + `description:`、`paths:` 無し → `trigger: always_on`)・削除分掃除。clone の場所を `.local/state/dotfiles/agent-skills-private-dir` に書き、残存する旧 `*-skills-dir` を削除する
  - `agy-agent-skills` (51、`windowsAgy`): public な agent-skills の `skills/` を `agy` 向けに `~/.gemini/config/skills/` へ実体ビルド展開する (無効 skill は除く。[公開の skill 置き場 (agent-skills)](#公開の-skill-置き場-agent-skills))
  - `agy-superpowers` (52、`windowsAgy`): superpowers の skill を `~/.gemini/config/skills/` へ中身を変えずに写す ([superpowers の skill (agy・Codex)](#superpowers-の-skill-agycodex))
  - `agy-hooks` (50): `%USERPROFILE%\.gemini\config\hooks.json` の `dotfiles-*` キー (`dotfiles-hooks` (PreToolUse の guard 7 つ (`docs-guard`・`xref-guard`・`gist-guard`・`install-iac-guard`・`op-guard`・`public-vocab-guard`・`ref-review-gate`)・PostToolUse の念押し 4 つ (`pr-assignee-nudge`・`video-offer-nudge`・`lang-nudge`・`run-through-nudge`)・PreInvocation の `nudge-inject`。[Claude Code の設定](#claude-code-の設定) の念押しの表。1 回の tool で exe が 1 回だけ起きる形にまとめ、`hooks\dotfiles-agy.exe` が runner と違う間は 1 本ずつの前の形で登録して知らせる)・長大コンテキスト対策の `dotfiles-compact-guard` (`pjp-hub.exe compact-guard pre-invocation` / `stop`、timeout 10。全会話の残量 `<= 25%` / 未取得時 `>= 300k` tokens の早期警告・反復崩壊ブレーキ (行/行内)・ターン間ループ 2 段階介入、ハブ `~/o`・`~/h` 向けの `Stop` 後自動 `/compact` 送信、および hc 子エージェント異常停止時の親ハブ即座通知)・子完了通知取りこぼし防止の `dotfiles-child-watch` (`pjp-hub.exe child-watch stop`、timeout 10。`~/h` ハブに未片付けの `live` な子がいるときだけハブ端末ごとに 1 本の切り離し裏監視を起動し、順向き `hc get` で完了・停止遷移を検知してローカル `hc send` で起こす。dotfiles-private の ADR 189)) を部分管理 (他キーと順序を維持、変更時のみバックアップ)。Go 製 `agy` の `cmd /c` 呼び出しで二重引用符が `\"` にエスケープされるのを避けるため引用符なしで出力する (空白・cmd 特殊文字入りパスは 8.3 短縮パス、取得不可時は `hooks\dotfiles-agy.exe` 相対パス、`pjp-hub.exe` は PATH 参照へフォールバック)
  - `agy-keybindings` (50): `%USERPROFILE%\.gemini\antigravity-cli\keybindings.json` の `prompt.submit_alternate = ["ctrl+enter", "alt+m"]` のみを部分管理 (他キーと順序を維持、変更時のみバックアップ)
  - `agy-settings` (50): `%USERPROFILE%\.gemini\antigravity-cli\settings.json` の `statusLine` と `trustedWorkspaces` (`pjp mq` 専用ワーカーディレクトリ `C:\Users\<user>\.local\state\pjp\mq\worker` 1 件の追記) を部分管理 (他キー・既存エントリと順序を維持、変更時のみバックアップ、`trustedWorkspaces` が配列以外や JSON 破損時は上書きせず失敗)。`agy-statusline` は描画に加えて残量 % を `%USERPROFILE%\.local\state\pjp\agy-context\<session_id>.json` (`XDG_STATE_HOME` があればそちら) へ原子的に控え、`dotfiles-compact-guard` と連携する。`agy-hooks` と同様に引用符なしで出力する (空白・cmd 特殊文字入りパスは 8.3 短縮パスへ解決し、解決不可時は失敗として壊れた設定を書かない)
  - `agy` (97): `Install-Agy.ps1 -IfMissing` で入っていないときだけ導入
  - `agy-hc-skill`・`agy-herdr-app-skill` (98、`windowsAgy` と `windowsHerdr`): `hc --skill`・`herdr-app --skill` から `%USERPROFILE%\.gemini\config\skills\{hc,herdr-app}\SKILL.md` を生成
  - `agy-op-reason-skill` (98、`onePassword` と `windowsAgy`): 入れた op-reason の `SKILL.md` を `%USERPROFILE%\.gemini\config\skills\op-reason\SKILL.md` に置く ([op-reason の手引き (skill)](#op-reason-の手引き-skill))
  - `agy-skill-list` (99、`windowsAgy`): 上の手順が skill を配り終えた後に、一覧の大きさを数え、上限の 8 割を超えたら ⚠ で知らせる ([agy の一覧](../nix/README.md#agy-antigravity-の一覧))
- 起動略語/関数 `a` (`win/powershell/dotfiles.ps1`) は `agent-selector agy` を呼び、打ってすぐ Enter で `agy-git --model gemini-4-neon-high --dangerously-skip-permissions` を起こす (`agy-git.exe` が `GIT_CONFIG_*` 5 組と `GCM_INTERACTIVE=never` を付けて `agy.exe` を起動する)。

### Antigravity (agy) の新しい版が出たとき

新しい版は `pin-updates`・`nix/scripts/check-winget-version.sh --json --dates agy` で確認できる (`Google.AntigravityCLI` の `winget-pkgs` 掲載から 7 日以上経った最新の版を選ぶ)。上げるときは `win/pins.json` の `tools.agy.version` と上の「今は」を更新し、`Install-Agy.Tests.ps1` を流す:

```sh
nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/agy/Install-Agy.Tests.ps1
```

上げたら、`agy models` で使えるモデルを確かめ、agent-selector の選択肢・既定と違えば直す (nix/README.md の「[モデルの選択肢と既定を直す](../nix/README.md#モデルの選択肢と既定を直す)」)。
入っている agy は自動更新で先に上がり、`agy models` は一覧をサーバから引くので、上げる前から増えていることもある。

## T3 Code

`t3-code/Install-T3Code.ps1` は、T3 Code (pingdotgg/t3code の desktop app。Claude Code などの会話を別の UI と端末から使う) を winget の
`T3Tools.T3Code` (user スコープの nullsoft。`%LOCALAPPDATA%\Programs\t3code`) で入れる。版は `win/pins.json` の `tools.t3-code.version` (今は 0.1.11) と、
Linux の `nix/pkgs/t3-code` の `version` の 2 か所で、同じ版にする。固定した版は新しく入れるときの版で、入れた後の更新は T3 Code の自動更新に任せる
(dotfiles-private の ADR 091 (`docs/adr/091_t3_code_opt_in_*`))。

- 入れるのは Windows の runner (手順 `t3-code` と `t3-code-settings`。T3 Code の会話のハブ `~/t3-hub` は手順 `t3-hub`。[T3 Code のハブ](#t3-code-のハブ-t3-hub))。minimum では既定で入れず、入れるホストは
  dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) に書く:

  ```toml
  [tools]
  windowsT3Code = true
  windowsClaudeCode = true      # T3 Code の会話だけの Claude の設定を置く手順 claude-t3 の switch (minimum では既定で off)

  [t3Code]
  clearClaudeEntrypoint = true   # クレジットを使う間だけ (下の「CLAUDE_CODE_ENTRYPOINT」)
  ```

- `t3-code-settings` が合わせるもの (T3 Code も書くので、決めたキーだけ。値は repo の `nix/files/t3-code/managed-settings.json` の 1 か所で、Linux の setup と共有。
  `launchArgs` だけは Windows だけで、値はこの PC の置き先で決まる):

  | 所 | 値 |
  | --- | --- |
  | ユーザー環境変数 `T3CODE_TELEMETRY_ENABLED` | `false` (テレメトリを切る。ブラウザ版・モバイル版の relay tracing と T3 Connect の Publish agent activity は、これでは止まらない) |
  | `providerInstances.claudeAgent` の `driver`・`config.homePath` | `claudeAgent`・`~/.claude-t3` (T3 の Claude は `CLAUDE_CONFIG_DIR=~/.claude-t3` で動く。`config` のほかのキーは残す) |
  | `providerInstances.claudeAgent.config.launchArgs` (Launch arguments) | `claude-t3` が出す文 ([T3 Code の会話だけの設定](#t3-code-の会話だけの設定))。`claude-t3` の置き先に 2 つのファイルがそろっているときだけ書く (そろっていなければ今の値を残し、※ で知らせる)。書いた後、`settings.json` は T3 の会話を開き直すと、`CLAUDE.t3.md` は新しい会話から効く (同じ節) |
  | `providerInstances.claudeAgent.environment` の `CLAUDE_CODE_ENTRYPOINT` | `[t3Code] clearClaudeEntrypoint = true` なら空の値の要素 (ほかの要素は残す)。false なら外す |
  | `defaultModelSelection` | Claude の Opus 5.6 (`claude-opus-5-6`)・effort high |
  | `defaultThreadEnvMode` | `worktree` (新しいスレッドを新しい worktree で始める) |

  UI で変えても、次の `dotfiles apply` で戻る (dotfiles が持つキー)。書いたら T3 Code を開き直す (タスクトレイからも終える)

### T3 Code を入れる

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps t3-code,t3-code-settings` | 入っていなければ入れ (UAC は出ない)、環境変数と settings.json を合わせる。入っていれば上げない (古ければ知らせる)。Launch arguments は `claude-t3` が置いたファイルがあるときだけ書く (無ければ `--steps` に `claude-t3` も足す) |
| `Install-T3Code -Check` (PowerShell) | 固定した版との差を出すだけ |
| `Install-T3Code` (PowerShell) | 固定した版に揃える (上げるときは T3 Code を閉じてから。pin も足す) |

入れた後に手でするもの (dotfiles は扱わない。`dotfiles check` の `t3-code-settings` の行が、claude-t3 のログインが無ければ ※ で知らせる):

1. Claude のログイン: T3 の Settings → Providers → Claude からログインする (資格情報は `%USERPROFILE%\.claude-t3\` に入る)
2. T3 Connect: T3 の Settings から T3 のアカウントでサインインする (Linux のマシンの T3 とつなぐのに使う。Linux 側は
   nix/README.md の「T3 Code」の `t3 connect`)

- **Linux のマシンに、この app から ssh でつながない**。ssh 側が `t3 serve --host 127.0.0.1 --port 3773` を起こして Linux の `~/.t3/userdata` を
  握り、Linux の service (`t3code.service`) が `ServerAlreadyRunningError` で起きなくなる (T3 Connect は `Environment link: pending server startup` の
  まま)。Linux の T3 には T3 Connect でつなぐ。ssh でつないでしまったら、Linux で `t3 serve` を止めて `systemctl --user restart t3code`

### CLAUDE_CODE_ENTRYPOINT

T3 は Claude に `CLAUDE_CODE_ENTRYPOINT=t3-code` を渡す。claude-t3 のアカウントでクレジットを使う間は、これだと `Credit balance is too low` で止まる
(ターミナルの `claude-t3` は動く)。空にすると Claude からは `sdk-cli` に見えて通るので、`[t3Code] clearClaudeEntrypoint = true` で空の値を渡す。
クレジットの期限 (2026-11-25) の後は、ホストの値から外す (次の `dotfiles apply` が settings.json から要素を外す)。

### T3 Code のハブ (~/t3-hub)

T3 Code の会話の集約ハブ `%USERPROFILE%\t3-hub` (`~/t3-hub`) は、herdr-app と hc のハブ `~/h` と同じ役割を T3 Code で持つハブで、`~/h` とは別に作る
(Dev Tracker の Repositories の行も `~/t3-hub`)。前は T3 Code の会話も `~/h` を使っていた。T3 Code の worktree のスレッドは `~/.t3/worktrees/t3-hub/…` に
worktree を切る。会話は skill `pjp-t3-hub` の手順で動き、repo を変える子は hc ではなく、T3 につないだマシンに T3 のスレッド (`t3_thread_launch`) で
立てる (dotfiles-private の `docs/superpowers/specs/2026-12-16-t3-hub-split-design.md`)。

- 作るのは runner の手順 `t3-hub` (order 98)。`hc-hub` と同じく、手順 `pjp-tools` が置いた公開の `pjp-hub.exe` で
  `check --dir %USERPROFILE%\t3-hub --flavor t3` を見て、差があれば `init --dir %USERPROFILE%\t3-hub --flavor t3` を打つ。雛形は
  `nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/t3/` (AGENTS.md・hook・.gitignore。hook は guard だけ)、`git config pjp.hub.skill` は `pjp-t3-hub`
- on になるのは `windowsT3Code` と `herdrHub` の両方が on のホスト (`pjp-t3-hub` は土台の skill `pjp-hc-hub` を読み替えて使い、`pjp-hc-hub` は
  `herdrHub` のホストにだけ置く)
- **T3 Code に足す** (一度だけ、手で): T3 Code の画面で `%USERPROFILE%\t3-hub` をプロジェクトとして足し、T3 Code の会話はそこで worktree のスレッドを作って
  始める。runner は足さない (手順 `t3-hub` がハブを作ったとき・check と dry-run でハブが無いときに、`[段 2: 画面]` の ※ で出す)
  - 前に T3 Code に `~/h` をプロジェクトとして足していたら、T3 Code の画面で外すかを決める (`~/h` の worktree で開いた T3 Code の会話は、`pjp hub hello`
    が「T3 Code の会話は T3 Code のハブ ~/t3-hub の worktree で立てる」と !! を出し、足し方を添える)
- T3 Code の会話で `pjp hub hello` を打つと、「この端末」・panel の代わりに「T3 のスレッド」・「T3 のリンク」・「T3 の設定」の行が出る。T3 Code の会話は
  env に `T3CODE_THREAD_ID` があり、`HC_TERMINAL_ID` が無い

| コマンド | すること |
| --- | --- |
| `dotfiles check --steps t3-hub` | `~/t3-hub` と雛形の差を見る (何も書かない) |
| `dotfiles apply --steps t3-hub` | `~/t3-hub` を作る・雛形との差だけ直す |
| `pjp hub check --flavor t3` (PowerShell) | 書かずに雛形との差を出す |
| `pjp hub init --flavor t3 --dir '<一時ディレクトリ>'` (PowerShell) | 雛形を試す (`~/t3-hub` には触らない) |

### T3 Code の新しい版が出たとき

新しい版の知らせ (`pin-updates`) にはまだ載せていない。上げるときは、winget に載った版を `winget show --id T3Tools.T3Code --versions`
で見て、`win/pins.json` の `tools.t3-code.version` と、Linux の `nix/pkgs/t3-code` の `version` と sha256 (GitHub の release の asset の digest) を同じ PR で
変える。`Install-T3Code.Tests.ps1` を流す:

```sh
nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/t3-code/Install-T3Code.Tests.ps1
```

- `Install-T3Code.ps1` は副作用の無い関数 (版の読み方・Uninstall キーの選び方・plan・winget の引数・状態の表) を `Install-T3Code.Tests.ps1` で確かめる。
  入っている版は、winget の manifest の ProductCode (`e9197887-efb3-55e0-985e-d6d3b5dd594a`) の HKCU の Uninstall キーの `DisplayVersion` で読む
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`T3 Code (winget の T3Tools.T3Code)`) と印 (`winget show --versions に無い`・
  `比べられない`) で分かれる。変えるときは向こうも直す

## Thorium Reader

`thorium/Install-Thorium.ps1` は、Thorium Reader (`edrlab/thorium-reader` の EPUB リーダー) を winget の `EDRLab.Thorium`
(user スコープの nullsoft installer、`--scope user --silent`) で入れる。版は `win/pins.json` の `tools.thorium.version` (今は `3.5.1`) の
1 か所で固定する。user スコープで入れるため、管理者の権限は要らず UAC の確認は出ない。固定した版は新しく入れるときの版で、入っている版の方が
新しくても下げずに揃っている扱いにする (dotfiles-private の ADR 130 (`docs/adr/130_win_thorium_winget_*`))。

- 入れるのは Windows の runner (手順 `thorium`)。minimum では既定で入れず、入れるホストは
  dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) の `[tools]` に書く:

  ```toml
  [tools]
  windowsThorium = true
  ```

### Thorium Reader を入れる

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps thorium` | 入っていなければ固定した版を入れ (user スコープ。UAC は出ない)、`winget pin` を足す。入っていれば上げない (古ければ知らせる) |
| `Install-Thorium -Check` (PowerShell) | 固定した版との差を出すだけ |
| `Install-Thorium` (PowerShell) | 固定した版に揃える (上げるときは Thorium Reader を閉じてから。pin も足す) |

### Thorium Reader の新しい版が出たとき

新しい版は `pin-updates`・`nix/scripts/check-winget-version.sh --json --dates thorium` で確認できる (`EDRLab.Thorium` の
`winget-pkgs` 掲載から 7 日以上経った最新の版を選ぶ)。上げるときは `win/pins.json` の `tools.thorium.version` と上の「今は」を更新し、
`Install-Thorium.Tests.ps1` を流す:

```sh
nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/thorium/Install-Thorium.Tests.ps1
```

- `Install-Thorium.ps1` は副作用の無い関数 (版の読み方・Uninstall キーの選び方・plan・winget の引数・状態の表) を `Install-Thorium.Tests.ps1` で確かめる。
  入っている版は、winget の manifest の ProductCode (`13998dff-ad91-57f4-b530-aa7ad6d4fea5`) の HKCU の Uninstall キーの `DisplayVersion` で読む
  (キーが無ければ `DisplayName` が `Thorium` に一致、または `Thorium Reader` / `Thorium <数字>` で始まるものを拾う)
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`Thorium Reader (winget の EDRLab.Thorium)`) と印 (`winget show --versions に無い`・
  `比べられない`) で分かれる。変えるときは向こうも直す

## Orca

`orca/Install-Orca.ps1` は、Orca (`stablyai/orca` の desktop app。git の worktree ごとに agent の terminal と内蔵ブラウザを並べる IDE) を
winget の `StablyAI.Orca` (electron-builder の per-user の nullsoft installer `orca-windows-setup.exe`、`--silent`) で入れる。版は
`win/pins.json` の `tools.orca.version` (今は `1.4.288`。winget-pkgs に 2026-12-04 に載った版) の 1 か所で固定する。installer は
このユーザーの `%LOCALAPPDATA%\Programs\` の下に入れるため、管理者の権限は要らず UAC の確認は出ない (manifest は `Scope` を書いていないので、
`--scope` は付けない)。キーバインドは `orca/keybindings.json` を `%USERPROFILE%\.orca\keybindings.json` に配る (このファイルの頭の表)。

- 入れるのは Windows の runner (手順 `orca`)。道具の switch `windowsOrca` は all で on、minimum では off。minimum のホストで入れるなら、
  dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) の `[tools]` に書く:

  ```toml
  [tools]
  windowsOrca = true
  ```

- 固定した版は新しく入れるときの版。入れた後は Orca が自分で上げる (Orca の Settings の Updates。既定の「Check」は裏で新しい版を確かめて
  知らせ、押すと上げる)。そのため、入っている版の方が固定した版より新しいのがふつうで、runner はそれを揃っている扱いにして下げない
  (dotfiles-private の ADR 153 (`docs/adr/153_win_orca_winget_*`))
- dotfiles の版の猶予 (公開から 7 日) に合わせるため、Orca の Settings → Updates の「Update delay」を `7 days` にする (Orca は公開から指定の
  日数がたつまで新しい版を出さない)。runner の手順 `orca-update-delay` が、Orca が閉じているときに Orca の profile の SQLite に書く
  ([後述](#orca-の-update-delay))。起動時のデフォルトモデルと effort (TUI・Native Chat 共通) も、runner の手順 `orca-agent-models` が
  `agent-selector` の既定と同期する ([後述](#orca-の既定モデルと-effort))。テレメトリはユーザー環境変数で切る ([後述](#orca-のテレメトリ))

### Orca を入れる

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps orca` | 入っていなければ固定した版を入れ (per-user。UAC は出ない)、`winget pin` を足す。入っていれば上げない (古ければ知らせる) |
| `Install-Orca -Check` (PowerShell) | 固定した版との差を出すだけ |
| `Install-Orca` (PowerShell) | 固定した版に揃える (上げるときは Orca を閉じてから。pin も足す) |

### Orca の CLI を PATH に足す

Orca は CLI (`orca`) を同梱の `%LOCALAPPDATA%\Programs\orca\resources\bin` (`orca.exe` と、それを呼ぶ薄い包みの `orca.cmd`) に置くが、PATH の頭に
足すのは Orca の中の端末だけで、installer も手順 `orca` もユーザーの PATH を触らない。runner の手順 `orca-cli-path` (order 98。Orca を入れる手順 `orca` の
後に流れ、道具の switch も同じ `windowsOrca`) が、この置き場をユーザーの PATH (`HKCU\Environment` の `Path`) の末尾に足すので、Orca の外の端末
(herdr-app の中の端末・PowerShell) でも `orca` と打てる (拡張子の無い `orca` は PATHEXT の順で `orca.exe` に当たる。dotfiles-private の
`docs/superpowers/specs/2026-12-12-orca-cli-path-and-hub-register-design.md`)。

- 足し方は launcher の置き場 (`%LOCALAPPDATA%\dotfiles\bin`) と同じ: 展開した絶対パスを、値の型 (REG_EXPAND_SZ など) と、ほかの要素の `%VAR%` の
  書き方を変えずに末尾へ足し、読み直して確かめる。入っているかは `%VAR%` を展開し、大文字小文字・区切りを見ずに比べる
  (`%LOCALAPPDATA%\Programs\orca\resources\bin` と書いた要素も入っているとみる)。Orca の画面の「CLI を入れる」も同じ置き場を同じ形で足すので、
  どちらが先でも二重にならない
- `orca.exe` が無い (Orca が入っていない・既定の置き場の外に入れた) ときは足さない
- 足しても、開いている端末と、動いている herdr-app・Claude Code には効かない。新しく開いた端末から効く
- やめるときは、ホストの値で `windowsOrca` を off にしても PATH の要素は残る (runner は消さない)。Windows の設定の「環境変数」で、ユーザーの `Path` から外す

| コマンド | すること |
| --- | --- |
| `dotfiles check --steps orca-cli-path` | 置き場がユーザーの PATH にあるかを出す。何も書かない |
| `dotfiles apply --steps orca-cli-path` | 無ければ末尾に足す (新しく開く端末から効く) |

### Orca のテレメトリ

Orca の Settings →「プライバシーとテレメトリ」→「匿名の使用状況データを共有する」の値は、Orca の SQLite
(`%APPDATA%\orca\profiles\local-default\profile-state.db` の `telemetry.optedIn`) にあり、ファイルで書く形ではない。Orca は、環境変数
`ORCA_TELEMETRY_DISABLED` か `DO_NOT_TRACK` の値が (前後の空白を除き小文字にして) `1` か `true` なら、画面の値より先に送信を止める
(Orca 1.4.286 の main の `chat-ui-launch-tip-cohort-*.js` で確かめた。`1`・`true` 以外の値は警告して無いものとみなす)。runner の手順
`orca-settings` (order 98。Orca を入れる手順 `orca` の後に流れ、道具の switch も同じ `windowsOrca`) が、この 2 つをユーザー環境変数に置く
(dotfiles-private の ADR 154 (`docs/adr/154_win_orca_telemetry_env_*`))。

| ユーザー環境変数 | 値 | 備考 |
| --- | --- | --- |
| `ORCA_TELEMETRY_DISABLED` | `1` | Orca だけが読む |
| `DO_NOT_TRACK` | `1` | Orca のほかの道具も読む汎用の変数。このユーザーで動く、この変数を読むほかの道具 (CLI など) の送信も止まりうる |

- 読み書きと、別の値が入っているときの扱いは `t3-code-settings` の `T3CODE_TELEMETRY_ENABLED` と同じ (runner の `steps/user_env.rs`)。
  `[Environment]::GetEnvironmentVariable(…, 'User')` で読み、`1` でなければ (`true` でも、Orca が認めない値でも) `1` で上書きする
- ユーザー環境変数は、書いた後に起こしたプロセスから見える。動いている Orca には効かないので、書いたら Orca を終えて (× で閉じてもタスクトレイに
  残るので、タスクトレイのアイコンからも終える) 起こし直す (apply の行の ※ が知らせる)
- 手元の診断ファイルを止める `ORCA_DIAGNOSTICS_DISABLED` は触らない
- やめるときは、ホストの値で `windowsOrca` を off にしても変数は残る (runner は消さない)。消すなら PowerShell で
  `[Environment]::SetEnvironmentVariable('ORCA_TELEMETRY_DISABLED', $null, 'User')` (`DO_NOT_TRACK` も同じ)

| コマンド | すること |
| --- | --- |
| `dotfiles check --steps orca-settings` | 2 つの変数の今の値を出す。何も書かない |
| `dotfiles apply --steps orca-settings` | `1` でない変数を `1` にする (書いたら Orca を起こし直す) |

### Orca の Update delay

Orca の Settings → Updates の「Update delay」(公開からこの日数がたつまで、Orca が新しい版を出さない) を、dotfiles の版の猶予と同じ 7 日にする。
runner の手順 `orca-update-delay` (order 98。Orca を入れる手順 `orca` の後に流れ、道具の switch も同じ `windowsOrca`) が、Orca が閉じているときに
Orca の profile の SQLite に書く (dotfiles-private の ADR 160 (`docs/adr/160_win_orca_update_delay_*`))。日数は runner の定数
(`src/steps/pin_updates/mod.rs` の `GRACE_DAYS`。[固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ)の猶予) から引く。

値の置き場所は Orca 1.4.286〜1.4.307 のソース (`stablyai/orca`) で確かめた:

- `%APPDATA%\orca\orca-profile-index.json` の `activeProfileId` の profile の `%APPDATA%\orca\profiles\<profile>\profile-state.db` (SQLite。WAL) の、
  表 `profile_state_documents` の `domain = 'settings'` の行の `payload` (settings 全体の JSON の 1 行) の、最上位の key `updateDelayDays` (数)。
  無ければ 0 (遅らせない)。Orca は行を `content_hash` (payload の sha256) で確かめ、書くたびに行と `profile_state_meta` の `revision` を 1 つ進める
- 外から設定する公式の口は無い (動いている Orca の RPC `settings.update` は `updateDelayDays` を受けず、CLI にも設定のコマンドが無い)。
  手順は、Orca の CLI が Orca の止まっているときに settings を書く `orca agent hooks on|off` と同じ手順で書く

手順がすること:

- Orca が動いている間は書かない。動いている Orca (画面の本体と、画面なしで動く orcad) は `%APPDATA%\orca\.profile-state-access\participants` に
  印を置くので、印の pid が生きていて、そのプロセスの名前が `orca` で始まれば、⚠ と `[段 2: 画面]` の ※ で、Orca を終えて (× で閉じてもタスクトレイに
  残るので、トレイのアイコンからも終える) から流し直すよう出す。ホスト名・OS の違う印・読めない印・ほかの `maintenance` の印があるときも書かない。
  印の pid が Orca でないプロセスに使い回されていれば (落ちた Orca の印が残り、再起動の後に pid が重なった)、その印は数えない
- 2 つ目の確かめとして、Orca の CLI (`%LOCALAPPDATA%\Programs\orca\resources\bin\orca.exe`) の `orca status --json` も見る。Orca が動いている
  (`app.running`・`runtime.reachable`) と答えたときと、確かめられなかったときは書かない (CLI が無ければ見ない)
- 書くときは、Orca の CLI と同じく `.profile-state-access\maintenance` に runner の pid の印を置いてから、もう一度読み、db を写し、Orca と同じ形
  (`BEGIN IMMEDIATE` の中で revision と hash を確かめ、settings の行と revision を書く) で書き、印を消す。印を置いている間 (読み直しから書き終える
  まで。PowerShell を 2 回起こすので十数秒) に起こした Orca は、「Orca could not start」の窓 (Profile state is in use) を出して終えるので、
  起こし直す。runner が途中で落ちて印が残ったら、次の `dotfiles apply --steps orca-update-delay` が片付ける (印に、Orca が読み飛ばすこの手順の
  目印と runner が作られた時刻を書いておき、pid が無い・使い回されたと見分ける)。pid が無ければ、次に起こした Orca も片付ける。check と dry-run は
  残った印を知らせるだけで消さない
- 書く前の db (と、あれば `-wal`) を `%LOCALAPPDATA%\dotfiles\state\orca-update-delay\backup\<UTC の時刻>-<pid>\` に写す (新しい方から 5 回分)。
  戻すときは、Orca を終えてから、写しの `profile-state.db` (`-wal` があればそれも) を profile のディレクトリへ写し戻し、profile のディレクトリの
  `profile-state.db-wal`・`profile-state.db-shm` のうち写しに無いものを消す
- 書き換えるのは `updateDelayDays` の値の字だけで、ほかのバイトは変えない (無ければ末尾に足す。Orca の画面で選んだときと同じ)。値が既に 7 なら書かない
- 確かめた形と違う (表の形の版が 3 でない・列が違う・profile id が違う・hash が合わない・key が数でない・`profile-state.db.authority` が無い など)
  ときは書かず、⚠ と、Orca の画面で `7 days` を選ぶ ※ を出す。Orca がまだ profile を作っていない (一度も起こしていない・settings がテレメトリの
  値だけ) ときも書かず、Orca を一度起こして終えてから流し直すよう ※ で出す
- SQLite は Windows に入っている `winsqlite3.dll` を PowerShell から呼ぶ (crate を足さない)。check と dry-run は読むだけで、Orca が閉じている
  ときは `immutable` で開いて、profile のディレクトリにファイルを作らない
- 新しく入れた PC では、手順 `orca-hub` が登録のために Orca を起こすので、その apply ではこの手順が ⚠ になる。Orca を終えてから
  `dotfiles apply --steps orca-update-delay` を流し直す
- やめるときは、ホストの値で `windowsOrca` を off にしても値は残る (runner は戻さない)。on のまま画面で選び直しても、次の apply で 7 日に戻す

| コマンド | すること |
| --- | --- |
| `dotfiles check --steps orca-update-delay` | 今の値を出す (書くものがあれば、Orca が動いているか)。前に落ちた runner の印が残っていれば知らせる。何も書かない |
| `dotfiles apply --steps orca-update-delay` | 前に落ちた runner の印があれば片付け、Orca が閉じていれば、db を写してから 7 日にする |

### Orca の既定モデルと effort

Orca の Settings → Agents にある各エージェント (`claude`・`antigravity`・`codex`) の起動時デフォルトモデルと effort を、`agent-selector`
(`nix/pkgs/agent-selector/src/choice.rs`) の既定と揃える。runner の手順 `orca-agent-models` (order 98。Orca を入れる手順 `orca` の後に流れ、
道具の switch も同じ `windowsOrca`) が、Orca が閉じているときに Orca の profile の SQLite に書く (dotfiles-private の ADR 184
(`docs/adr/184_win_orca_agent_models_*`))。定数と `choice.rs` の既定の一致は runner の試験 (`orca_agent_models::tests::defaults_match_agent_selector`)
が突き合わせる。

値の置き場所と反映範囲は Orca 1.4.288 の実コードで確かめた:

- `%APPDATA%\orca\profiles\<profile>\profile-state.db` の `profile_state_documents` (`domain = 'settings'`) の最上位キー `agentLaunchChoices` が、
  TUI (`terminal`) と Native Chat (`chat`) の両方の既定設定の正本になる
- TUI 起動 (`projectAgentLaunchProfile`) は `agentLaunchChoices[agent]` から `--model`・`--effort` (`codex` は `-m`・`-c model_reasoning_effort=...`)
  を組み立て、権限設定 (`agentPermissionDefault`・`agentPermissionOverrides`) やユーザー引数 (`agentDefaultArgs`) と合成して起動する
- Native Chat 起動 (`structuredLaunchSeedOptions`) は `[remembered(nativeChatSessionOptions), defaults(agentLaunchChoices), action, explicit]` の順で
  重ねるため、`agentLaunchChoices` が前回のチャット選択履歴 (`nativeChatSessionOptions`) より優先される。そのため `nativeChatSessionOptions` は
  書き換えず、チャット内での一時的なモデル切替が `dotfiles check` の差分にならない形にする
- `antigravity` は Orca のモデルカタログ・Settings 画面・TUI 起動のいずれも family 名と effort を分ける (`gemini-4-neon` + `effort: "high"`) ため、
  `agent-selector` の `AGY_DEFAULT_MODEL` (`gemini-4-neon-high`) を Orca の `parseAntigravityLevelModelId` と同じ規則で分解して書き込む

手順がすること:

- SQLite の読み書き・排他 (`participants`・`maintenance`・`orca status --json` 二重チェック)・stale maintenance の掃除・スキーマ検証は
  `orca-update-delay` と同じ共通基盤 (`win/runner/src/steps/orca_profile_state/`) を使う。Orca が動いているときは書かず、`[段 2: 画面]` の ※ で
  Orca を終えて (タスクトレイからも) `dotfiles apply --steps orca-agent-models` を流し直すよう出す
- 書く前の db (と、あれば `-wal`) を `%LOCALAPPDATA%\dotfiles\state\orca-agent-models\backup\<UTC の時刻>-<pid>\` に写す (新しい方から 5 回分)
- 書き換えるのは `agentLaunchChoices` の値のうち `claude`・`antigravity`・`codex` の `model` と `options.effort` だけ。`agentLaunchChoices` 内の
  他エージェント、対象 3 エージェントの `fastMode`・`serviceTier` 等の他オプション、および `agentLaunchChoices` 外のトップレベル設定
  (`defaultTuiAgent`・権限設定・`agentDefaultArgs`・`nativeChatSessionOptions` 等) のバイト列は変えない
- 対象 3 エージェントがすでに揃っていれば書かない。確かめた形と違うときは書かず、Orca の Settings → Agents で手動設定するよう ※ で出す
- やめるときは、ホストの値で `windowsOrca` を off にしても値は残る (runner は戻さない)。on のまま画面で変えても、次の apply で `agent-selector` の
  既定に戻す

| コマンド | すること |
| --- | --- |
| `dotfiles check --steps orca-agent-models` | 3 エージェントの今の設定と目標値の差を出す (書くものがあれば、Orca が動いているかも)。何も書かない |
| `dotfiles apply --steps orca-agent-models` | 前に落ちた runner の印があれば片付け、Orca が閉じていれば、db を写してから `agentLaunchChoices` を揃える |

### Orca のハブ (~/o)

Orca の会話の集約ハブ `%USERPROFILE%\o` (`~/o`) は、herdr-app と hc のハブ `~/h` と同じ役割を Orca で持つハブで、`~/h` とは別に作る
(Dev Tracker の Repositories の行も `~/o`)。Orca が `~/o` を repo として登録し、会話ごとに `~/orca/workspaces/o/…` に worktree を切る。
会話は skill `pjp-orca-hub` の手順で動き、repo を変える子は hc ではなく Orca の子 worktree (`orca worktree create --parent-worktree …`。
別のマシンの子は pair したサーバー (Orca の environment) に立てる) で立てる (dotfiles-private の `docs/superpowers/specs/2026-12-11-orca-hub-design.md`・
`2026-12-13-orca-hub-paired-server-design.md`)。

- 作るのは runner の手順 `orca-hub` (order 98)。`hc-hub` と同じく、手順 `pjp-tools` が置いた公開の `pjp-hub.exe` で
  `check --dir %USERPROFILE%\o --flavor orca` を見て、差があれば `init --dir %USERPROFILE%\o --flavor orca` を打つ。雛形は
  `nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/orca/` (AGENTS.md・hook・.gitignore。hook は、Claude Code・Antigravity・Codex CLI のどれにも、guard・
  発言時の `pjp mq` 未読差し込み `pjp mark hook prompt`・ターンの終わりに cc-pages の panel を出し直す `pjp mark hook stop`。Codex CLI は hook の中身が
  変わったら `/hooks` で信頼し直す)、`git config pjp.hub.skill` は `pjp-orca-hub`
- on になるのは `windowsOrca` と `herdrHub` の両方が on のホスト (`pjp-orca-hub` は土台の skill `pjp-hc-hub` を読み替えて使い、`pjp-hc-hub` は
  `herdrHub` のホストにだけ置く。skill `pjp-orca-hub` を置くのも同じ 2 つが on のホスト)
- **Orca への登録** (一度だけ): 手順 `orca-hub` の 2 行目が、`orca status --json` で Orca の runtime に届けば `orca repo list --json` に `~/o` が
  あるかを見て (大文字小文字・区切りを見ずに比べる)、無ければ `orca repo add --path <%USERPROFILE%\o の絶対パス> --json` で登録する (CLI は手順
  `orca-cli-path` と同じ置き場の `orca.exe` を絶対パスで打つ。`orca repo add` は同じ場所の登録があれば、それを返す)。`orca repo list` は動いている
  Orca にしか聞けないので、登録を確かめたら印 (`%LOCALAPPDATA%\dotfiles\state\orca-hub.registered.json`) を書き、Orca が止まっていても印があれば
  起こさない (apply のたびに Orca を起こさない)
  - 印が無く Orca が止まっていれば、apply で `orca open` で起こし (前面は取らない)、runtime に届くまで 60 秒待ってから登録する。起こした Orca は
    開いたまま。SSH の会話 (Win32-OpenSSH はセッション 0) では起こさない (PC のデスクトップの端末で流す)
  - 動いている Orca の一覧に無ければ、印があっても登録し直す (Orca の画面で外したなら、次の apply が登録し直す)
  - 登録できない (起こせない・runtime に届かない・断った) ときは ⚠ にし、Orca の画面の Add Project で `%USERPROFILE%\o` を開くよう
    `[段 2: 画面]` の ※ で出す (ハブの行はそのまま)
  - 前に Orca に `~/h` を登録していたら、Orca の画面で外す (hide) かを決める (`~/h` を Orca で開いた会話は、`pjp hub hello` が「Orca の会話は
    Orca のハブ ~/o の worktree で立てる」と !! を出す)
- Orca の会話で `pjp hub hello` を打つと、「この端末」・panel・hc の machine の代わりに「Orca の worktree」・「Orca」(`orca status`)・
  「Orca の repo の登録」(`orca repo list` に `~/o` があるか) の行が出る。Orca の会話は env に `ORCA_WORKTREE_ID` があり、`HC_TERMINAL_ID` が無い
  (`HC_TERMINAL_ID` があれば hc の形、無ければ Orca、どちらも無く `T3CODE_THREAD_ID` があれば T3 Code の形 (T3 Code のハブ `~/t3-hub`))

| コマンド | すること |
| --- | --- |
| `dotfiles check --steps orca-hub` | `~/o` と雛形の差と、Orca に登録しているかを見る (何も書かない。Orca を起こさない) |
| `dotfiles apply --steps orca-hub` | `~/o` を作る・雛形との差だけ直し、Orca に登録していなければ登録する (止まっている Orca は、登録を確かめた印が無いときだけ起こす) |
| `pjp hub check --flavor orca` (PowerShell) | 書かずに雛形との差を出す |
| `pjp hub init --flavor orca --dir '<一時ディレクトリ>'` (PowerShell) | 雛形を試す (`~/o` には触らない) |

### Orca の新しい版が出たとき

新しい版は `pin-updates`・`nix/scripts/check-winget-version.sh --json --dates orca` で確認できる。上げるときは、`StablyAI.Orca` の
`winget-pkgs` 掲載から 7 日以上たった最新の版を選ぶ (Orca はほぼ毎日版が出るので、`--dates` の `age` が 7 以上のもののうち最新のもの)。
`win/pins.json` の `tools.orca.version` と上の「今は」を更新し、`Install-Orca.Tests.ps1` を流す:

```sh
nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/orca/Install-Orca.Tests.ps1
```

- 固定した版は新しいマシンで入れるときの版なので、入っているマシンは上げなくてよい (Orca が自分で上げる)
- `Install-Orca.ps1` は副作用の無い関数 (版の読み方・Uninstall キーの選び方・plan・winget の引数・状態の表) を `Install-Orca.Tests.ps1` で確かめる。
  入っている版は、winget の manifest の ProductCode (`2b325ec9-0ed1-575f-ad70-e08307aee879`) の HKCU の Uninstall キーの `DisplayVersion` で読む
  (キーが無ければ `DisplayName` が `Orca` に一致、または `Orca <数字>` で始まるものを拾う)
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`Orca (winget の StablyAI.Orca)`) と印 (`winget show --versions に無い`・
  `比べられない`) で分かれる。変えるときは向こうも直す

## GitLab CLI (glab)

`glab/Install-Glab.ps1` は、GitLab の公式 CLI (`glab`) を winget の `GLab.GLab` (Inno Setup、`--scope user --silent`、`/CURRENTUSER` で
`%LOCALAPPDATA%\Programs\glab` に入る) で固定した版に揃える。版は `win/pins.json` の `tools.glab.version` (今は `1.140.0`。winget-pkgs に
2026-12-15 に載った版) の 1 か所で固定する。user スコープで入れるため、管理者の権限は要らず UAC の確認は出ない。常駐しない CLI ツールなので、
runner は入っていないときの導入だけでなく、版のずれ (古いときの `winget upgrade --include-pinned`・新しいときの `winget uninstall` 後の `winget install`) や
pin 無しも揃える (`Policy::Sync`。dotfiles-private の ADR 169 (`docs/adr/169_glab_linux_win_*`))。

- 入れるのは Windows の runner (手順 `glab`)。道具の switch `windowsGlab` は `almost`・`all` で既定 on、`minimum` で既定 off。minimum のホストで入れるなら、
  dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) の `[tools]` に書く:

  ```toml
  [tools]
  windowsGlab = true
  ```

- machine スコープ (`HKLM`、`%ProgramFiles%\glab`) の GLab が既に入っているときは二重インストールを避けるため手を出さず、`winget uninstall --id GLab.GLab --exact --scope machine`
  で外してから入れ直すよう案内する。また `glab.exe` が動いているときは入れ替えずに終わらせるよう案内する
- 認証設定ファイル (`glab auth login`) は dotfiles では管理しない。使い方は Linux 側と同じ ([`nix/README.md` の「GitLab の CLI (glab)」](../nix/README.md#gitlab-の-cli-glab))

### GitLab CLI (glab) を入れる

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps glab` | 固定した版を入れて `winget pin` を足す (user スコープ。UAC は出ない)。版のずれや pin 無しも揃える |
| `Install-Glab -Check` (PowerShell) | 固定した版との差を出すだけ |
| `Install-Glab` (PowerShell) | 固定した版に揃える (入れ替えるときは動いている `glab` を終わらせてから。pin も足す) |

### GitLab CLI (glab) の新しい版が出たとき

新しい版は `pin-updates`・`nix/scripts/check-winget-version.sh --json --dates glab` で確認できる (`GLab.GLab` の
`winget-pkgs` 掲載から 7 日以上たった最新の版を選ぶ)。上げるときは `win/pins.json` の `tools.glab.version` と上の「今は」を更新し、
`Install-Glab.Tests.ps1` を流す:

```sh
nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/glab/Install-Glab.Tests.ps1
```

- `Install-Glab.ps1` は副作用の無い関数 (版の読み方・Uninstall キーの選び方・plan・winget の引数・状態の表) を `Install-Glab.Tests.ps1` で確かめる。
  入っている版は、winget の manifest の ProductCode (`{679C50AE-F48A-46D1-9493-77F095E9884D}_is1`) の Uninstall キー (`HKCU`・`HKLM`) の `DisplayVersion` で読む
  (キーが無ければ `DisplayName` が `GLab` に一致、または `GLab ` で始まるものを拾う)
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`glab (winget の GLab.GLab)`)、締めの行 (`→ Install-Glab で入れる`・
  `→ Install-Glab で揃える`・`→ ※ の手順で直す`)、印 (`machine スコープの glab が入っている`・`winget show --versions に無い`・`比べられない`) で分かれる。変えるときは向こうも直す

## AWS CLI

`aws-cli/Install-AwsCli.ps1` は、AWS CLI (`aws`) を winget の `Amazon.AWSCLI` (WiX MSI、`--scope user --silent`、
`%LOCALAPPDATA%\Programs\Amazon\AWSCLIV2` に入る) で固定した版に揃える。版は `win/pins.json` の `tools.aws-cli.version`
(今は `2.44.1`。winget-pkgs に 2026-12-15 に載った版) の 1 か所で固定する。user スコープで入れるため、管理者の権限は要らず
UAC の確認は出ない。常駐しない CLI ツールなので、runner は入っていないときの導入だけでなく、版のずれ (古いときの `winget upgrade --include-pinned`・
新しいときの `winget uninstall` 後の `winget install`) や pin 無しも揃える (`Policy::Sync`。dotfiles-private の ADR 172 (`docs/adr/172_win_aws_gcloud_cli_*`))。

- 入れるのは Windows の runner (手順 `aws-cli`)。道具の switch `windowsAwsCli` は `almost`・`all` で既定 on、`minimum` で既定 off。minimum のホストで入れるなら、
  dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) の `[tools]` に書く:

  ```toml
  [tools]
  windowsAwsCli = true
  ```

- machine スコープ (`HKLM`、`%ProgramFiles%\Amazon\AWSCLIV2`) の AWS CLI が既に入っているときは二重インストールを避けるため手を出さず、
  `winget uninstall --id Amazon.AWSCLI --exact --scope machine` で外してから入れ直すよう案内する。また `aws.exe` が動いているときは入れ替えずに終わらせるよう案内する
- `Amazon.AWSCLI` の WiX MSI は版ごとに `ProductCode` が変わり、`DisplayVersion` に末尾 `.0` が付く (`2.44.1.0`)。また per-user MSI でも Windows Installer の仕様で
  Uninstall キーが `HKCU` ではなく `HKLM` に出ることがあるため、探索元と `DisplayName` で user / machine スコープを厳格に判別する:
  - user スコープ: `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall` と
    `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\<現在ユーザーSID>\Products\*\InstallProperties` から
    `DisplayName` が `AWS Command Line Interface v2 (User)` のものだけを拾う (現在ユーザーの SID が取れない・`UserData` が読めないときは、
    `%LOCALAPPDATA%\Programs\Amazon\AWSCLIV2\aws.exe` の存在を確かめたうえで `HKLM` の `Uninstall` から `(User)` を拾うフォールバックを使う)
  - machine スコープ: `HKLM` の `Uninstall` (`WOW6432Node` を含む) と
    `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Products\*\InstallProperties` から
    `DisplayName` が `AWS Command Line Interface v2` または `AWS Command Line Interface` のものだけを拾う (`(User)` は除外する)
  - 取得した `DisplayVersion` は末尾 `.0` を落として 3 桁 (`2.44.1`) に揃えて比べる

### AWS CLI を入れる

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps aws-cli` | 固定した版を入れて `winget pin` を足す (user スコープ。UAC は出ない)。版のずれや pin 無しも揃える |
| `Install-AwsCli -Check` (PowerShell) | 固定した版との差を出すだけ |
| `Install-AwsCli` (PowerShell) | 固定した版に揃える (入れ替えるときは動いている `aws` を終わらせてから。pin も足す) |

### AWS CLI の新しい版が出たとき

新しい版は `pin-updates`・`nix/scripts/check-winget-version.sh --json --dates aws-cli` で確認できる (`Amazon.AWSCLI` の
`winget-pkgs` 掲載から 7 日以上たった最新の版を選ぶ)。上げるときは `win/pins.json` の `tools.aws-cli.version` と上の「今は」を更新し、
`Install-AwsCli.Tests.ps1` を流す:

```sh
nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/aws-cli/Install-AwsCli.Tests.ps1
```

- `Install-AwsCli.ps1` は副作用の無い関数 (4 桁 `DisplayVersion` の正規化・Uninstall キーの選び方・plan・winget の引数・状態の表) を `Install-AwsCli.Tests.ps1` で確かめる
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`aws-cli (winget の Amazon.AWSCLI)`)、締めの行 (`→ Install-AwsCli で入れる`・
  `→ Install-AwsCli で揃える`・`→ ※ の手順で直す`)、印 (`machine スコープの AWS CLI が入っている`・`winget show --versions に無い`・`比べられない`) で分かれる。変えるときは向こうも直す

## Google Cloud CLI (gcloud)

`gcloud/Install-Gcloud.ps1` は、Google Cloud CLI (`gcloud`) の bundled Python 同梱版アーカイブ
(`https://storage.googleapis.com/cloud-sdk-release/google-cloud-sdk-<版>-windows-x86_64-bundled-python.zip`。ホストの Python は不要) を
`curl.exe` で取得し、dotfiles 側の固定 SHA-256 と厳格に照合したうえで Path Traversal を検査してから
`%LOCALAPPDATA%\Programs\google-cloud-sdk` に展開し、その `bin` をユーザーの PATH の末尾に追加する。
版と SHA-256 は `win/pins.json` の `tools.gcloud` (`version` と `releases.<版>.zip`、今は `596.0.1`。GCS に 2026-12-18 に公開された版) で固定する。
ユーザー領域への配置のため管理者の権限は要らず、UAC の確認は出ない (`Policy::Sync`。dotfiles-private の ADR 172 (`docs/adr/172_win_aws_gcloud_cli_*`))。

- 入れるのは Windows の runner (手順 `gcloud`)。道具の switch `windowsGcloud` は `almost`・`all` で既定 on、`minimum` で既定 off。minimum のホストで入れるなら、
  dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) の `[tools]` に書く:

  ```toml
  [tools]
  windowsGcloud = true
  ```

- zip には `platform\bundledpython\python.exe`・`.install\` manifest・`properties` (`disable_usage_reporting = True`) がすべて同梱されており、
  `bin\gcloud.cmd` / `bin\gcloud.ps1` が相対パスで bundled Python を自動選択するため、`install.bat` は実行せずにオフライン・非対話で配置する
- zip の中のシンボリックリンクは置かず、置かなかった数を 1 行出す。管理者の権限か開発者モードが無いと作れず、`tar.exe` が 1 つでも作れないと失敗を
  返すため (権限で中身が変わらないよう、作れる PC でも置かない)。`596.0.1` では 6 つで、gsutil に同梱されたライブラリの文書と試験用の証明書だけなので、
  `gcloud`・`gsutil`・`bq` を動かすのには要らない
- 置き場所配下のプロセス (`python.exe`・`gcloud-crc32c.exe` 等) が動いているときは入れ替えずに止まって知らせる。また PATH 上で dotfiles 以外の
  `gcloud` (公式 Windows インストーラ等) が先に引かれるときは ⚠ と ※ で案内する

### Google Cloud CLI (gcloud) を入れる

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps gcloud` | 固定した版の zip を SHA-256 検証して展開し、ユーザーの PATH に `bin` を足す (UAC は出ない)。版のずれや欠損も揃える |
| `Install-Gcloud -Check` (PowerShell) | 固定した版・展開ファイル・ユーザー PATH との差を出すだけ (ネットワーク不使用) |
| `Install-Gcloud` (PowerShell) | 固定した版に揃える (入れ替えるときは動いている `gcloud` / `gsutil` / `bq` を終わらせてから) |
| `Install-Gcloud -InstallDir <一時dir>` | 一時ディレクトリに展開して動作を確かめる (ユーザーの PATH には触らない) |

### Google Cloud CLI (gcloud) の新しい版が出たとき

新しい版は `pin-updates`・`nix/scripts/check-gcloud-version.sh --json --dates` で確認できる (GCS の `cloud-sdk-release` に
公開されて 7 日以上たった版を選ぶ)。GCS 上に公式 `.sha256` ファイルは存在しないため、対象 zip をダウンロードして SHA-256 を実測し、
`win/pins.json` の `tools.gcloud` (`version` と `releases.<版>.zip`)・上の「今は」を更新して `Install-Gcloud.Tests.ps1` を流す:

```sh
curl -fsSL -o /tmp/gcloud.zip "https://storage.googleapis.com/cloud-sdk-release/google-cloud-sdk-<版>-windows-x86_64-bundled-python.zip"
sha256sum /tmp/gcloud.zip
nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/gcloud/Install-Gcloud.Tests.ps1
```

- `Install-Gcloud.ps1` は副作用の無い関数と一時ディレクトリでの擬似 zip 検証・展開を `Install-Gcloud.Tests.ps1` で確かめる。Linux の pwsh では .NET で
  展開するので、`tar.exe` で展開する道は CI の `win-runner` が Windows で流して見る
- 試験は本物の zip を見ない。版を上げる PR では、Windows の PC のふつうの権限 (管理者でも開発者モードでもない) で
  `win/gcloud/Install-Gcloud.ps1 -InstallDir <一時dir>` を流し、「揃った」で終わることと、置いた `bin` の `gcloud.cmd version`・`gsutil.cmd version`・
  `bq.cmd version` が動くことを見る (置かなかったシンボリックリンクが要るものに変わっていないかも、ここで分かる)
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`Google Cloud CLI (gcloud、`)、締めの行 (`→ Install-Gcloud で入れる`・
  `→ Install-Gcloud で揃える`・`→ ※ の手順で直す`)、印 (`PATH で dotfiles の gcloud より先に別の gcloud が引かれる`) で分かれる。変えるときは向こうも直す

## MuPDF (mutool)

`mupdf/Install-MuPDF.ps1` は、MuPDF の公式 Windows 配布アーカイブ
(`https://mupdf.com/downloads/archive/mupdf-<版>-windows.zip`) を `curl.exe` で取得し、dotfiles 側の固定 SHA-256 と厳格に照合したうえで
Path Traversal とシンボリックリンクを検査してから、zip 内の `mupdf-<版>-windows/` 配下を `%LOCALAPPDATA%\Programs\mupdf` に展開し、
そのディレクトリをユーザーの PATH の末尾に追加する。版と SHA-256 は `win/pins.json` の `tools.mupdf` (`version` と `releases.<版>.zip`、今は
`1.28.5`。2026-09-25 に公開された版) で固定する。ユーザー領域への配置のため管理者の権限は要らず、UAC の確認も常駐プロセスも出ない (`Policy::Sync`)。

- 入れるのは Windows の runner (手順 `mupdf`)。道具の switch `windowsMupdf` は `almost`・`all` で既定 on、`minimum` で既定 off。minimum のホストで入れるなら、
  dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) の `[tools]` に書く:

  ```toml
  [tools]
  windowsMupdf = true
  ```

- 置き場所配下のプロセス (`mutool.exe`・`mupdf.exe`・`mupdf-gl.exe`) が動いているときは入れ替えずに止まって知らせる。また PATH 上で dotfiles 以外の
  `mutool` が先に引かれるときは ⚠ と ※ で案内する

### MuPDF (mutool) を入れる

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps mupdf` | 固定した版の zip を SHA-256 検証して展開し、ユーザーの PATH に `%LOCALAPPDATA%\Programs\mupdf` を足す (UAC は出ない)。版のずれや欠損も揃える |
| `Install-MuPDF -Check` (PowerShell) | 固定した版・展開ファイル・ユーザー PATH との差を出すだけ (ネットワーク不使用) |
| `Install-MuPDF` (PowerShell) | 固定した版に揃える (入れ替えるときは動いている `mutool` / `mupdf` を終わらせてから) |
| `Install-MuPDF -InstallDir <一時dir>` | 一時ディレクトリに展開して動作を確かめる (ユーザーの PATH には触らない) |

### MuPDF (mutool) の新しい版が出たとき

公式のリリース一覧 (`https://mupdf.com/releases/`) で Windows 配布 zip (`mupdf-<版>-windows.zip`) の公開日を確認し、公開から 7 日以上たった安定版を選ぶ
(GitHub タグだけで Windows zip が未配布の版は選ばない)。対象 zip をダウンロードして SHA-256 を実測し、`win/pins.json` の `tools.mupdf`
(`version` と `releases.<版>.zip`)・上の「今は」を更新して `Install-MuPDF.Tests.ps1` を流す:

```sh
curl -fsSL -o /tmp/mupdf.zip "https://mupdf.com/downloads/archive/mupdf-<版>-windows.zip"
sha256sum /tmp/mupdf.zip
nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/mupdf/Install-MuPDF.Tests.ps1
```

- `Install-MuPDF.ps1` は副作用の無い関数と一時ディレクトリでの擬似 zip 検証・展開を `Install-MuPDF.Tests.ps1` で確かめる
- 版を上げる PR では、Windows で `win/mupdf/Install-MuPDF.ps1 -InstallDir <一時dir>` を流し、「揃った」で終わることと、置いた `mutool.exe -v` が
  期待する版を出すことを確かめる
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`MuPDF (mutool、`)、締めの行 (`→ Install-MuPDF で入れる`・
  `→ Install-MuPDF で揃える`・`→ ※ の手順で直す`)、印 (`PATH で dotfiles の mutool より先に別の mutool が引かれる`) で分かれる。変えるときは向こうも直す

## Google Chrome

`chrome/Install-Chrome.ps1` は、Google Chrome が入っていなければ winget の `Google.Chrome` (machine スコープの wix。Google の enterprise の MSI) で
入れる。版は固定しない (`winget pin` も足さない)。Chrome は自分で上がる (Google の自動更新) うえ、winget の `Google.Chrome` は Google の「最新版」の
URL の MSI を指すので、winget には新しい版しか残らない。そのため `skipped-versions.txt`・新しい版の知らせ (`pin-updates`) にも
載せない ([PowerToys を入れる](#powertoys-を入れる-winget)と同じ形)。

- 入っているかは、`chrome.exe` が `%ProgramFiles%\Google\Chrome\Application\`・`%ProgramFiles(x86)%\Google\Chrome\Application\`・
  `%LOCALAPPDATA%\Google\Chrome\Application\` のどれかにあるかで見る。winget 以外で入れた Chrome (Google の配布ページの installer など) も
  「入っている」とみて、何もしない (上げも入れ直しもしない)
- 入れるときは Windows のデスクトップに UAC の確認と、進み具合の小さな窓が出る (per-machine の MSI なので `--silent` を付けない。
  [Tailscale](#tailscale) と同じ)。SSH の会話では UAC を出せないので、デスクトップの端末で流す
- 入れるのは Windows の runner (手順 `chrome`)。道具の switch `windowsChrome` は all で on、minimum では off
  (入れるときの UAC の確認を通せない PC (会社の PC など) があるので、minimum に入れない)。minimum のホストで入れるなら、ホストの値
  (dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` か、手元の `host.toml`) の `[tools]` に書く (`windowsAgy` を使うホストは要る):

  ```toml
  [tools]
  windowsChrome = true
  ```

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps chrome` | 入っていなければ入れる (UAC の確認が 1 回出る)。入っていれば何もしない |
| `Install-Chrome -Check` (PowerShell) | 入っているかを出すだけ (入っていれば終了コード 0、入っていなければ 3) |
| `Install-Chrome` (PowerShell) | 入っていなければ入れる (`-IfMissing` を付けても同じ) |

- `Install-Chrome.ps1` は副作用の無い関数 (置き場所の候補・winget の引数・終了コード・状態の表) と流れを `Install-Chrome.Tests.ps1` で確かめる:

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/chrome/Install-Chrome.Tests.ps1
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`Google Chrome (winget の Google.Chrome`) と締めの行
  (`→ Install-Chrome で入れる`) で分かれる。変えるときは向こうも直す

## 1Password

`1password/Install-1Password.ps1` は、1Password のデスクトップアプリが入っていなければ winget の `AgileBits.1Password` の MSIX
(`--installer-type msix`。manifest は MSIX と machine スコープの MSI を並べる) で入れる。版は固定しない (`winget pin` も足さない。1Password は
自分で上がる)。`skipped-versions.txt`・新しい版の知らせ (`pin-updates`) にも載せない。

- 入っているかは 2 つの形で見て、どちらかがあれば何もしない (winget 以外で入れた 1Password も数える):
  - MSIX: `Get-AppxPackage -Name Agilebits.1Password` の `PackageFamilyName` が `Agilebits.1Password_amwd9z03whsfe` のもの (置き場所は
    `C:\Program Files\WindowsApps\Agilebits.1Password_…`)。PowerShell 7 から打ったときは、Windows PowerShell 5.1 に読ませる
    ([Claude Desktop](#claude-desktop) と同じ)
  - exe: `1Password.exe` が `%LOCALAPPDATA%\1Password\app\8\` (旧来の exe の installer) か `%ProgramFiles%\1Password\app\8\` (machine スコープの MSI) にある
- MSIX を読めず (Get-AppxPackage を打てない)、exe も無ければ、入っているか分からないので入れにいかない (終了コード 2。runner は確かめられなかったと出す)
- MSIX は打ったユーザーに入り、管理者の権限は要らないので UAC の確認は出ない (Claude Desktop の MSIX は Cowork の常駐を Windows のサービスとして
  登録するために昇格して入れるが、1Password の MSIX はサービスを持たない)。サインインは 1Password を開いて手でする
- 1Password を使う設定の道具の switch `onePassword` (WSL の op の wrapper の op-reason・git の署名・SSH の agent) とは別の switch で、こちらは
  アプリを入れるだけ (設定には触らない)
- 入れるのは Windows の runner (手順 `1password`)。道具の switch `windowsOnePassword` は all で on、minimum では off。
  minimum のホストで入れるなら、dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) の `[tools]` に書く:

  ```toml
  [tools]
  windowsOnePassword = true
  ```

| コマンド | すること |
| --- | --- |
| `dotfiles apply --steps 1password` | 入っていなければ MSIX を入れる (UAC は出ない)。入っていれば何もしない |
| `Install-1Password -Check` (PowerShell) | 入っているかを出すだけ (入っていれば終了コード 0、入っていなければ 3、確かめられなければ 2) |
| `Install-1Password` (PowerShell) | 入っていなければ入れる (`-IfMissing` を付けても同じ) |

- `Install-1Password.ps1` は副作用の無い関数 (置き場所の候補・Get-AppxPackage の行の読み方・winget の引数・終了コード・状態の表) と流れを
  `Install-1Password.Tests.ps1` で確かめる:

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/1password/Install-1Password.Tests.ps1
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`1Password (winget の AgileBits.1Password`) と締めの行
  (`→ Install-1Password で入れる`) で分かれる。変えるときは向こうも直す

## Claude Desktop

`claude-desktop/Install-ClaudeDesktop.ps1` は、Claude Desktop (Claude のデスクトップ版。Cowork (VM の中で動くエージェント) も使う) を winget の
`Anthropic.Claude` の MSIX で入れる。版は `-Version` の既定値 (今は `5.11492.5`) の 1 か所で固定する。固定した版は新しく入れるときの版で、入れた後の
更新は Claude Desktop の自動更新 (約 4 時間ごと) に任せる (dotfiles-private の ADR 099 (`docs/adr/099_win_claude_desktop_msix_*`))。

- 入れるのは Windows の runner (手順 `claude-desktop`)。既定はグループ `all` だけ on (`almost`・`minimum` では off。入れるときに UAC の確認が
  出る手順)。`almost`・`minimum` のホストで入れるなら、dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`)
  に書く ([ホストの値](#ホストの値)):

  ```toml
  [tools]
  windowsClaudeDesktop = true
  ```

- winget の manifest は MSIX (x64・arm64) と旧来の exe (Squirrel。user スコープで `%LOCALAPPDATA%\AnthropicClaude` に入る) を並べ、winget は名指し
  しないと exe を選ぶ。Cowork は MSIX でしか動かないので、`--installer-type msix` で名指しする
- MSIX は Cowork の常駐 (`CoworkVMService`。localSystem で動く Windows のサービス) を持ち、Windows はそれを管理者の権限で入れたときだけ登録する
  (管理者の権限の無い登録は `0x80073D28` で断られる)。そこで ps1 は、winget を昇格した Windows PowerShell (System32 のもの) で流す。UAC の確認は入れる・
  上げるときの 1 回だけ (pin を足すだけなら出ない。昇格した会話から打てば出ない)。昇格した側の出力は受け取れないので、昇格した側が winget の出力を
  一時ファイル (`%TEMP%\dotfiles-claude-desktop-*.log`) に書いて winget の終了コードで終わり、ps1 がそのファイルを読んで出して消す
- MSIX は打ったユーザーに入る (UAC で昇格しても同じユーザー)。UAC の確認で別の管理者の資格情報を入れると、そのユーザーに入る (ps1 は入れた後に
  このユーザーの `Get-AppxPackage` に出なければ、そう ※ で知らせる)。この入れ方 (そのユーザーのまま昇格して入れる) で Cowork まで使うには、Claude を
  使うユーザーが管理者 (UAC で自分を昇格できる) であることが要る
- 入っている版は `Get-AppxPackage -Name Claude` の `Version` で読む (PackageFamilyName が `Claude_pzs8sxrjxfjjc` のもの)。MSIX の版は `5.11492.5.0` の
  4 つ組で、winget の版の末尾に `.0` を足したものなので、4 つ組にそろえて比べる。PowerShell 7 の Appx は読めないことがあるので、PowerShell 7 から打った
  ときは Windows PowerShell 5.1 に読ませる
- 入れた後に `winget pin add` で `winget upgrade --all` から外す (版は Claude Desktop の自動更新と `Install-ClaudeDesktop` で動かし、管理者の権限の無い
  `winget upgrade --all` に MSIX を上げさせない)。Claude Desktop の自動更新は止めない (`disableAutoUpdates` は書かない)
- `-Check` は Cowork の常駐の有無と状態 (`Get-Service CoworkVMService`)、仮想マシン プラットフォームの on・off (`Win32_OptionalFeature` の `InstallState`。
  管理者の権限は要らない) も出す。どちらも知らせるだけで、終了コードには数えない
- `-Check` は Claude の設定の「システムトレイ」と「スタートアップ時に実行」も見張り、on なら ⚠ と直し方を出して終了コードを 1 にする (設定は書き換え
  ない。[システムトレイとスタートアップ時に実行](#システムトレイとスタートアップ時に実行))
- off のホスト (`false` を書いた・グループの既定が off) でも、入っている Claude Desktop を runner は消さない (見なくなるだけ)。消すなら Claude を終えてから (☰ > File > Exit)、PowerShell で
  `winget pin remove --id Anthropic.Claude --exact` の後に `winget uninstall --id Anthropic.Claude --exact` を打つ

### Claude Desktop を入れる

| 打つもの | すること |
| --- | --- |
| `dotfiles apply --steps claude-desktop` | 入っていなければ MSIX を入れる (UAC の確認が 1 回出る。SSH の会話では出せないので、デスクトップの端末で流す)。入っていれば上げない (古ければ知らせる)。旧来の exe の Claude が残っていれば、入れずに外し方を出す。システムトレイ・スタートアップ時に実行が on なら ⚠ で知らせる (書き換えない) |
| `Install-ClaudeDesktop -Check` (PowerShell) | 固定した版との差を出すだけ。揃っていれば (入っている版の方が新しいときも) 終了コード 0、差があれば 1、入っていなければ 3。旧来の exe の Claude が残っていれば、入っていなくても 1。システムトレイかスタートアップ時に実行が on なら、版が揃っていても 1 |
| `Install-ClaudeDesktop` (PowerShell) | 揃える (入れる・古ければ上げる・pin を足す)。入れる・上げるときは UAC の確認が 1 回出る (上げるときは先に Claude を終える) |

入れた後に手でするもの (dotfiles は扱わない): スタートメニューの Claude を開いてサインインし、設定 > デスクトップアプリ の「システムトレイ」を off に
する (既定で on。off にするまで、`Install-ClaudeDesktop -Check` は終了コード 1 で、runner は入った扱いにして ⚠ の行を出す)。Cowork は Claude の中で
始める (初めて使うときに、Cowork の workspace (VM) を落とす)。

#### 旧来の exe の Claude

`claude.com/download` の `Claude Setup.exe` は、管理者の承認が無いと旧来の exe (Squirrel) で入れる。旧来の exe の Claude を開くと Cowork が無い。
ps1 は旧来の exe (`%LOCALAPPDATA%\AnthropicClaude\Update.exe` か、HKCU の Uninstall の `AnthropicClaude`) を見つけたら ⚠ の行と外し方を出し、終了コードを
1 にする (MSIX が入っていなくても 3 にしない)。外すのは人で、外すまで MSIX は入れない・上げない: winget は旧来の exe も manifest の ProductCode
(`AnthropicClaude`) で `Anthropic.Claude` と数え、入れる手を上げる手に切り替えるので、MSIX が入らないまま落ちる見込み (winget のソースを読んだ見立て。
実機では確かめていない)。runner は「旧来の exe の Claude が残っている」の行にし、UAC も出さない。外したら `dotfiles apply` (か `Install-ClaudeDesktop`) で
MSIX を入れる。外し方 (Anthropic の案内のとおり、管理者でない会話で):

1. Claude を終える (☰ > File > Exit)
2. 管理者でない PowerShell で `& "$env:LOCALAPPDATA\AnthropicClaude\Update.exe" --uninstall -s` を打つ
3. 終わったら `%LOCALAPPDATA%\AnthropicClaude` と、スタートメニューの `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Claude.lnk` を消す

MSIX を入れた後に旧来の exe を入れた PC などで、両方が入っていると、`winget pin add` が相手を決められないことがある。そのときは旧来の exe を外してから
`Install-ClaudeDesktop` を打ち直す。

#### 仮想マシン プラットフォーム

Cowork には Windows の仮想マシン プラットフォーム (`VirtualMachinePlatform`) も要る。on にするには Windows の再起動が要るので、runner は on にしない。
off なら ps1 が ※ の行で、runner が `·` の行 (終了コードに数えない) で知らせる。on にするには、管理者の PowerShell で
`Enable-WindowsOptionalFeature -Online -FeatureName VirtualMachinePlatform -All` を打ち、Windows を再起動する (シャットダウンでなく再起動。高速
スタートアップでは仮想化の機能が起きないことがある)。

#### システムトレイとスタートアップ時に実行

Claude の設定 > デスクトップアプリ の「システムトレイ」(Claude をシステムトレイで実行し続ける) と「スタートアップ時に実行」(Windows にサインイン
したときに Claude を起こす) は off にしておく。システムトレイが on だと、窓を閉じても Claude は終わらずにトレイで動き続ける (開いていないつもりでも、
リモートから操作できるまま)。ps1 は MSIX が入っているときにこの 2 つを読み、on なら ⚠ の行と直し方 (その切り替えを off にする) を出して、版と pin が
揃っていても終了コードを 1 にする。runner も直すことがある行 (⚠) で知らせ、何も打たない。
設定は、Claude の窓の ☰ → ファイル → 設定 (Ctrl+カンマ) で開き、左の一覧で「デスクトップアプリ」を選ぶ (設定の窓は前に開いていた節で開くので、
この一手が要る)。runner の ※ の行にも同じ開き方を添える。

- dotfiles は設定を書き換えない (システムトレイの値は、開いている Claude が自分で書き直すファイルにある)
- システムトレイ: `%LOCALAPPDATA%\Claude-Data\<PackageFamilyName の小文字>\claude_desktop_config.json` (`claude_pzs8sxrjxfjjc`) の
  `preferences.menuBarEnabled`。値もファイルも無ければ、Claude の既定の on として ⚠ にする (入れた直後は、Claude を開いてから off にする)。同じ folder の
  `config.json` (サインインの token を持つ) は読まない
- スタートアップ時に実行: MSIX の startup task `ClaudeStartup` の状態。
  `HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\Claude_pzs8sxrjxfjjc\ClaudeStartup` の `State`
  (`StartupTaskState` と同じ数で、2 と 4 が on)。鍵か値が無ければ、manifest の既定の off
- 読めないとき (JSON が壊れている・知らない値・鍵が読めない) は「不明」と出して ⚠ にしない (runner は `·` の行で知らせる。Claude の設定画面で確かめる)
- 置き場 (設定のファイルの場所・startup task の TaskId と既定の off) は 5.11492.5 と 6.28899.6 の MSIX の manifest で、システムトレイの既定の on は
  6.28899.6 で確かめた。off にしたのに ⚠ が消えなければ、Claude の更新で置き場が変わったかもしれない (`-Check` の表の行を見る)

### Claude Desktop の新しい版が出たとき

新しい版の知らせ (`pin-updates`) には載せていない (T3 Code と同じ)。Claude Desktop は入れた後に自分で上がり (約 4 時間ごと)、
版がよく出る (公開 (winget の manifest の `ReleaseDate`) が 2026-10-23〜11-20 の版が 13) ので、固定した版が上げ遅れて困るのは新しく入れるマシンだけで、
それも入れた後すぐ自動更新で上がる。上げるときは、`winget show --id Anthropic.Claude --versions` に載った版のうち、公開から 7 日を過ぎた版を選び
(公開日は `winget show --id Anthropic.Claude --version <版>` の `Release Date`)、
`win/pins.json` の `tools.claude-desktop.version` と上の「今は」を変えて、`Install-ClaudeDesktop.Tests.ps1` を流す:

```sh
nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/claude-desktop/Install-ClaudeDesktop.Tests.ps1
```

固定した版が winget から消えると、新しいマシンでは入れられない。そのときは ps1 が ⚠ の行と直し方を出し、runner も打たずに知らせる。

### Install-ClaudeDesktop.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (版の読み方・`Get-AppxPackage` の行の読み方と選び方・plan・winget の引数・システムトレイとスタートアップ時に実行の読み方・状態の表・
  締めの行・昇格した側に渡す本文) は `Install-ClaudeDesktop.Tests.ps1` で確かめる。昇格した側に渡す本文は、偽の winget を置いて今の PowerShell で実際に流し、出力と終了コードを読めるかを
  確かめる (昇格はしない)。入れる流れ (`Invoke-InstallClaudeDesktop`) は、Windows に触る関数を同じ名前の偽物に差し替えて流し、打つ winget・昇格・締めの行・
  終了コードを確かめる。Linux の pwsh で流すので Windows には触らない (このファイルは manifest に無いので配られない)
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`Claude Desktop (winget の Anthropic.Claude`) と印 (`winget show --versions に無い`・
  `比べられない`・`UAC の確認を断った`・`旧来の exe の Claude が残っている`・`仮想マシン プラットフォーム (VirtualMachinePlatform) が off`・
  `Claude Desktop のシステムトレイが on`・`Claude Desktop のスタートアップ時に実行が on`・
  `システムトレイの設定 (claude_desktop_config.json の preferences.menuBarEnabled) が読めない`・
  `スタートアップ時に実行の状態 (startup task ClaudeStartup の State) が読めない`) で分かれる。変えるときは向こうも直す (runner の試験が、ps1 の
  コメントでない行にこれらの印があるかを突き合わせる)
- winget・Appx・サービス・レジストリ・UAC に触る本物の部分は、実機で `-Check` と本番を打って確かめる

## Codex CLI

`codex/Install-Codex.ps1` は、OpenAI の Codex CLI (コーディング エージェントの CLI) を、GitHub の release (`openai/codex` の tag `rust-v<版>`) の
package (`codex-package-<target>.tar.gz`) から入れる。版と target ごとの sha256 は `nix/pkgs/codex/releases.json` の 1 か所で固定し、Linux と macOS の
home-manager が入れる codex (`nix/pkgs/codex`。`dotfiles.codex.enable`) と同じ版にする ([`nix/README.md`「Codex CLI の設定と導入」](../nix/README.md#codex-cli-の設定と導入)。
設計は dotfiles-private の `docs/superpowers/specs/2026-12-14-codex-github-release-design.md`)。前は winget の `OpenAI.Codex` の portable で入れていた
(dotfiles-private の ADR 118 (`docs/adr/118_codex_cli_*`))。前の形で入っていれば、`Install-Codex` が外す ([後述](#前に-winget-で入れた-codex-cli))。

| 道具 | 取得元 | 固定した版 (`nix/pkgs/codex/releases.json`) | 置き場所 |
| --- | --- | --- | --- |
| Codex CLI | GitHub の release の `codex-package-x86_64-pc-windows-msvc.tar.gz` (arm64 は `codex-package-aarch64-pc-windows-msvc.tar.gz`) | `0.177.3` | `%LOCALAPPDATA%\Programs\codex` に package の形のまま (`bin\codex.exe` と helper の `codex-code-mode-host.exe`・`codex-exec-server.exe`、同梱の rg の `codex-path\rg.exe`、sandbox の helper などの `codex-resources\`、`codex-package.json`)。ユーザーの PATH の末尾に `%LOCALAPPDATA%\Programs\codex\bin` |

- 入れて揃えるのは Windows の runner の手順 `codex` (order 97。clone の `nix/pkgs/codex/releases.json` を `-ReleasesFile` で渡す)。minimum では既定で
  入れず、入れるホストは dotfiles-private のホストの値 (`win/hosts/<ユーザー>@<PC>.toml`) に書く:

  ```toml
  [tools]
  windowsCodex = true
  ```

- ログイン (codex を起こして手でする) は dotfiles では扱わない。設定一式 (`%USERPROFILE%\.codex\` と `%LOCALAPPDATA%\dotfiles\bin\codex-git.exe`) は runner の 8 つの手順が管理し、`windowsClaudeCode = false` のホストでも単独で動く (dotfiles-private の ADR 129):
  - `codex-files` (50): `AGENTS.md` (`win/codex/AGENTS.windows.md` + `nix/files/agents/INSTRUCTIONS.md` の `codex` 展開 + タスク管理節 (`devTracker` なら `INSTRUCTIONS.dev-tracker.md`、それ以外で `windowsCcPages` なら `INSTRUCTIONS.cc-pages-tracker.md`)、32,768 bytes 上限検査)・公開 skill の実体ビルド展開 (`~/.codex/skills/`、`win/claude-code/skip-skills.txt`・`metadata.pjp-targets`・`pjp-t3-hub`・`!devTracker` 時の `pjp-dev-tracker`・`!(!devTracker && windowsCcPages)` 時の `pjp-cc-pages-tracker` は除外)・`hooks\dotfiles-codex.exe`・`%LOCALAPPDATA%\dotfiles\bin\codex-git.exe` とユーザー PATH 追加
  - `codex-skills` (50、`windowsCodex` と `privateSkills`): `agent-skills-private` (旧 `claude-skills`) の `skills/` を `codex` 向けに `~/.codex/skills/` へ実体ビルド展開し、clone の場所を `.local/state/dotfiles/agent-skills-private-dir` に書き、残存する旧 `*-skills-dir` を削除する
  - `codex-agent-skills` (51、`windowsCodex`): public な agent-skills の `skills/` を `codex` 向けに `~/.codex/skills/` へ実体ビルド展開する (無効 skill は除く。[公開の skill 置き場 (agent-skills)](#公開の-skill-置き場-agent-skills))
  - `codex-superpowers` (52、`windowsCodex`): superpowers の skill を `~/.codex/skills/` へ中身を変えずに写す ([superpowers の skill (agy・Codex)](#superpowers-の-skill-agycodex))
  - `codex-config` (50): `%USERPROFILE%\.codex\config.toml` に `project_doc_fallback_filenames = ["CLAUDE.md"]`、`[tui.keymap.composer]` (`queue = "tab"`, `submit = "enter"`)、および `pjp mq` 専用ワーカーディレクトリ 1 件の `[projects."<path>"]` (`trust_level = "trusted"`、`\\?\` なしの通常の Windows パス) を部分管理 (他設定・コメント・CRLF/LF を保持、生成後 TOML 再パース検証、変更時のみバックアップ)。`windowsCuaDriver = true` のホストではあわせて `[mcp_servers.cua_driver_dotfiles]` (`enabled = false`) と `[mcp_servers.cua_driver_dotfiles.env]` を配置・更新し、off 時は安全に削除する。hc send (herdr の space 間のやり取り・`pjp child send`) は貼り付けて Enter で送るので、Enter は作業中でもすぐ送る submit にしておく (Enter を queue にすると、作業中の Codex には積まれるだけでターンが終わるまで届かない)。Ctrl+Enter は submit に入れない (herdr-app の上の `codex.exe` では、改行を含む文 (メモ帳の CRLF の文など) を貼ると行の区切りが ConPTY を通って Ctrl+Enter として届き、submit に Ctrl+Enter があると 1 行ごとに送ってしまうため)。前の値 (`queue = "enter"`, `submit = "ctrl-enter"`・`submit = ["enter", "ctrl-enter"]`) は apply で書き換わる
  - `codex-hooks` (50): `%USERPROFILE%\.codex\hooks.json` の `PreToolUse` の `dotfiles-codex.exe` の登録 (guard の `docs-guard` (matcher に `apply_patch` も)・`xref-guard`・`gist-guard`・`install-iac-guard`・`op-guard`・`public-vocab-guard`・`ref-review-gate` と念押しの `lang-nudge`) と `PostToolUse` の念押し (`pr-assignee-nudge`・`video-offer-nudge`・`run-through-nudge`。Claude Code の設定の念押しの表) と `Stop` の `child-watch` (`& '<pjp-hub.exe>' 'child-watch' 'stop' '--agent' 'codex'`、timeout 10。dotfiles-private の ADR 189) を、1 回の tool で exe が 1 回だけ起きる形にまとめて (`hooks\dotfiles-codex.exe` が runner と違う間は 1 本ずつの前の形で登録して知らせる) 部分管理 (他設定を保持、変更時のみバックアップ。足した・中身を変えた hook は Codex の `/hooks` で信頼すると動く)。コマンドは `& '<exe>' 'codex-hook' '<名前>' …; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1` の形で、前半を crate `winquote` の `powershell::join` で組む (Codex は hook の command をユーザーの shell (pwsh。無ければ Windows PowerShell 5.1) に `-NoProfile -Command` で渡す。呼び出し演算子と一重引用符なので、プロファイルのパスの空白・`$ % & ( ) ^ @ !`・バッククォートを PowerShell が展開せず、`'` は `''` に、ASCII でない字は `$('…'+[char]0x…)` になる。パスに ``[ ] ` * ?`` があると、PowerShell の `&` がワイルドカードとして読むので、exe の部分は版で分けた `$(if ($PSVersionTable.PSVersion.Major -lt 6) {'<それらをバッククォートで escape したパス>'} else {Microsoft.PowerShell.Management\Get-Item -LiteralPath '<パス>'})` になる (winquote 0.1.1 から)。後ろの行は Codex が `-Command` の後ろに足すのと同じ形で、`-Command` が exe の 0 以外の終了コードを 1 に潰すのを防ぎ、exe が起きないとき (パスが無いなど) は 1 で返す。`exit $LASTEXITCODE` だけだと、起きないときに 0 (hook が通った) になる)。winquote が組めないパス (UTF-8 でない・NUL を含む) なら、手順は誤りで止まり、hooks.json を書かない。前の 2 つの形 (`"<exe>" codex-hook <guard>`・`cmd.exe /d /c "<exe>" codex-hook <guard>`) の登録は apply で今の形に置き換わる。本物の pwsh と 5.1 に渡して exe に届く argv と終了コード・exe が無いときの終了コードを、`[ ]` を含むプロファイルのパス (名前の合う別の exe を隣に置いたものも) で見る試験は `runner/tests/codex_hook_powershell.rs` (Windows の CI)。`windowsAskReason` のホストでは、ask-reason の hook (`& '<ask-reason.exe>' 'hook' 'codex'`) も `PreToolUse` と `PostToolUse` の末尾に置く ([ask-reason の hook](#ask-reason-の-hook))
  - `codex-hc-skill`・`codex-herdr-app-skill` (98、`windowsCodex` と `windowsHerdr`): `hc --skill`・`herdr-app --skill` から `%USERPROFILE%\.codex\skills\{hc,herdr-app}\SKILL.md` を生成
  - `codex-op-reason-skill` (98、`onePassword` と `windowsCodex`): 入れた op-reason の `SKILL.md` を `%USERPROFILE%\.codex\skills\op-reason\SKILL.md` に置く ([op-reason の手引き (skill)](#op-reason-の手引き-skill))
- 起動略語/関数 `x` (`win/powershell/dotfiles.ps1`) は `agent-selector codex` を呼び、打ってすぐ Enter で `codex-git -c 'model_reasoning_effort="high"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon` を起こす (`codex-git.exe` が `GIT_CONFIG_*` 5 組と `GCM_INTERACTIVE=never` を付けて `codex.exe` を起動する)
- 入れた後は、新しい PowerShell を開くと `codex` と打てる (`Install-Codex` がユーザーの PATH に足すのは、これから開く PowerShell の分。herdr-app の
  中の端末なら herdr-app を上げ直してから)
- 消すなら、codex を終わらせてから `%LOCALAPPDATA%\Programs\codex` を消し、ユーザーの環境変数 `Path` から `%LOCALAPPDATA%\Programs\codex\bin` の行を
  外す (昇格は要らない)。switch を off にしても runner は消さない

| 打つもの | すること |
| --- | --- |
| `Install-Codex -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、差があれば 1、入っていなければ 3 (この PC の CPU に合う package が無ければ、入っていなくても 1) |
| `Install-Codex` (PowerShell。昇格していないもの) | 揃える (入れる・入れ替える (上げる・下げる)・署名や package の形の合わないものを入れ直す・ユーザーの PATH に `bin` を足す・前に winget で入れたものを外す・前の `Install-Codex` が足した `codex-path` の行を抜く) |
| `Install-Codex -InstallDir <一時ディレクトリ>` (PowerShell) | 置き場所だけを替えて本番と同じく入れる (試すとき。ユーザーの PATH と前の winget のものには触らない) |
| `dotfiles apply --steps codex` (PowerShell) | runner の手順で揃える (`windowsCodex` が on のホストだけ。入っていなければ入れ、版・ユーザーの PATH・前の winget のものがずれていれば揃える。PATH で別の codex が先に引かれる・昇格した会話で前の winget のものを外せない・winget の記録の無い残りは知らせるだけ) |
| `nix/scripts/check-codex-version.sh` (WSL・CI) | 固定した版の release の asset の digest と `codex-package_SHA256SUMS` が `releases.json` の sha256 と同じかを確かめ、新しい版を知らせる ([後述](#codex-cli-の新しい版が出たとき))。GitHub Actions の `codex-version` は、固定した版を変える PR と merge の後の main で、新しい版を見ない形 (`--pinned-only`) で流す |

### package の形と置き場所

- codex は、自分の exe (symlink をたどった先) の親の `bin` の隣に `codex-package.json` があれば package の形と読み、同梱の rg (`codex-path\rg.exe`)・
  helper (`bin\codex-code-mode-host.exe` など)・resources (sandbox の `codex-resources\codex-command-runner.exe`・`codex-windows-sandbox-setup.exe` など)
  を使う (codex の `codex-rs/install-context`)。`codex doctor` では、install method が `other (package <置き場所>, …)`、search provider が `bundled`、
  update action が `manual or unknown` になる。名前を替えた写しや `.cmd` の shim は作らない (`.cmd` の shim は Ctrl+C で「バッチ ジョブを終了しますか」が
  出て、引数の引用符も崩れる)
- 置き場所を公式の install.ps1 の形 (`%USERPROFILE%\.codex\packages\standalone\releases\…`) にしないのは、そこに置くと codex が公式の install.ps1 で
  入れたものと読み、最新の版へ上げる手 (公式の install.ps1 を流し直す) を出すため。`%LOCALAPPDATA%\Programs\codex` の codex は自分では上がらず、版は
  `releases.json` を上げる PR で上げる
- 入れるときは、落とした tar.gz の sha256 を `releases.json` の値と照らし (公式の `codex-package_SHA256SUMS` と GitHub の asset の digest と同じ値)、
  `System32\tar.exe` で隣の `codex.new` に展開してから、`codex-package.json` (layoutVersion 1・版・target・entrypoint が `bin/codex.exe`)・公式の
  install.ps1 が見るファイル・`bin` と `codex-resources` の exe の Authenticode (Valid で、発行先が `CN="OpenAI OpCo, LLC", O="OpenAI OpCo, LLC",
  L=San Francisco, S=California, C=US`、発行元が Microsoft ID Verified CS の CA)・`codex.exe --version` を確かめる。どれかが合わなければ何も変えずに
  止まる。同梱の rg (`codex-path\rg.exe`) は ripgrep の build で署名が無い (sha256 で確かめる)
- 前の版は `codex.old` に退けて入れ替え、終わったら消す (入れ替えに失敗したら前の版を戻す)。入れ替えるときに置き場所の exe が動いている (別の端末の
  会話など) と、置き換えられないので何も変えずに止まり、PID とパスを出す。終わらせてから打ち直す
- `codex.exe --version` を打った直後は、Windows (Defender などのウイルス対策と見られる) がその exe を調べている間、exe のあるフォルダの名前を
  変えられない (アクセス拒否。別の Windows の PC で、2〜2.4 秒ほど続いた)。そのため、名前を変える (`codex.new` → 置き場所・置き場所 → `codex.old`・
  戻すとき) と、`codex.new`・`codex.old` を消すのが、アクセス拒否・共有違反で断られたときだけ、250 ms おきに 30 秒まで打ち直す。30 秒を越えたら、
  ファイルが使われているかもしれないと出して止まる (前の版のまま)。しばらく待って打ち直し、続くなら codex と置き場所を開いているもの (エクスプローラー
  など) を閉じてから打ち直す
- 入っているものは、`-Check` のたびに `bin\codex.exe` の署名・`codex --version`・`codex-package.json` とファイルを見る。署名が合わなければ版を読まずに
  入れ直す (合わない exe は動かさない)
- PATH で別の codex (npm の `@openai/codex` の `codex.cmd`・公式の install.ps1 の `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin\codex.exe` など) が先に
  引かれると、`-Check` の「PATH の codex」が ⚠ になる。揃える手順では直らないので、※ の行の手順でその置き場所を外す

### 前に winget で入れた Codex CLI

前の `Install-Codex` が winget で入れた `OpenAI.Codex` の portable (winget の記録 (アプリと機能の行) と
`%LOCALAPPDATA%\Microsoft\WinGet\Packages\OpenAI.Codex_Microsoft.Winget.Source_8wekyb3d8bbwe`・`WinGet\Links\codex.exe`) があれば、`Install-Codex` は
新しい置き場所に入れた後に外す (`-Check` の「winget の codex」の行)。

1. 前の `Install-Codex` がユーザーの PATH に足した `…\OpenAI.Codex_Microsoft.Winget.Source_8wekyb3d8bbwe\codex-path` の行を抜く (`winget uninstall` は
   置き場所を PATH の文字列から部分一致で抜くので、残したまま外すと `\codex-path` (ドライブの直下。普通のユーザーもフォルダを作れる) に化けて残る)
2. `winget pin remove --id OpenAI.Codex --exact` で pin を外し、`winget uninstall --id OpenAI.Codex --exact --source winget --silent` で外す
3. 化けた `\codex-path` の行が残っていれば抜く

- winget は昇格せずに打つ (UAC の確認は出ない)。winget 1.30 は、昇格した会話 (UAC で昇格した PowerShell・管理者として実行した端末) から user
  スコープの portable を外すのを `0x8A15007D` で断るので、昇格した会話では外さずに ※ で知らせる (昇格していない PowerShell で打ち直す)
- 前の codex が動いていると外せないので、終わらせてから打ち直す。winget が無ければ外せないと知らせる
- winget の記録が無いのに置き場所か `WinGet\Links\codex.exe` が残っていれば (手で消しかけたなど)、`Install-Codex` は消さずに ※ で知らせる。中身を
  見て、要らなければ消す

### Codex CLI の新しい版が出たとき

固定した版より新しい版が出て 7 日たつと、runner の `pin-updates` が知らせる ([固定した版より新しい版の知らせ](#固定した版より新しい版の知らせ)。出た日は GitHub の
release が出た日で、tag が `rust-v<X.Y.Z>` (alpha などの後ろの付かない形) の release だけを数える)。依存の更新の skill の候補
(`nix/scripts/windows-pin-updates.sh`) にも出る。codex は数日おきに版を出すので、知らせはよく出る。

GitHub Actions の `codex-version` は、固定した版を変える PR と merge の後の main で、書いた版の release の asset の digest と
`codex-package_SHA256SUMS` が `releases.json` の sha256 と同じかを確かめる (`nix/scripts/check-codex-version.sh --pinned-only`。違えば落ちる。新しい版が
あっても落ちない)。上げる PR で「違う」と落ちたら、先に、書いた値の写し間違いを見る。写し間違いでなければ、公開の後で差し替えられているかも
しれないので、固定した値を今の値に書き換えずにわけを確かめる。

上げるとき:

1. release notes で、package の形 (`codex-package.json`・`bin`・`codex-path`・`codex-resources`)・sandbox・helper に触る変更が無いかを見る
2. `nix/pkgs/codex/releases.json` の `version` と 5 つの target の `sha256` を新しい版 (公開から 7 日たったもの) にする。sha256 は、その release の
   `codex-package_SHA256SUMS` の `codex-package-<target>.tar.gz` の行の値 (手元で `nix/scripts/check-codex-version.sh` を流しても、7 日たったいちばん
   新しい版の値が出る)。Linux の package は
   cosign の署名 (`.sigstore`) でも確かめられる:

   ```sh
   cosign verify-blob \
     --bundle codex-package-x86_64-unknown-linux-musl.tar.gz.sigstore \
     --certificate-identity 'https://github.com/openai/codex/.github/workflows/rust-release.yml@refs/tags/rust-v<版>' \
     --certificate-oidc-issuer https://token.actions.githubusercontent.com \
     codex-package-x86_64-unknown-linux-musl.tar.gz
   ```

   Windows の package の exe の署名 (Authenticode) は `Install-Codex` が入れる前に確かめる (試すなら `Install-Codex -InstallDir <一時ディレクトリ>`)
3. 上の道具の表の版を直し、`codex/Install-Codex.Tests.ps1` を流して PR を出す (`codex-version` が書いた sha256 を確かめ、nix の CI が Linux と macOS の
   package を作って `codex --version` と package の形を照らす)
4. merge したら、Windows で `dotfiles --self-update apply --steps codex` (clone を進めてから流す) を流す (UAC の確認は出ない。昇格していない PowerShell
   で流す)。codex が動いていて止まったら、終わらせてから `Install-Codex`。Linux と macOS は `~/dotfiles/setup --update`
5. `Install-Codex -Check` が「揃っている」になり、新しい PowerShell で `codex --version` が新しい版を出し、`codex doctor` の install method が
   `other (package …)`・search provider が `bundled` のままかを確かめる
6. 新しい版の `codex debug models` で使えるモデル (visibility が `list` のもの) と effort の値を確かめ、agent-selector の選択肢・既定と違えば直す
   (nix/README.md の「[モデルの選択肢と既定を直す](../nix/README.md#モデルの選択肢と既定を直す)」。release notes で先に分かれば、2. の PR に入れてもよい。
   Windows と Linux・macOS の codex は同じ版 (`nix/pkgs/codex/releases.json`) なので、一覧はその版の 1 つで見る)

見送るとき: `nix/pkgs/codex/skipped-versions.txt` に「版 理由」を 1 行足して commit する。版を戻すときは `releases.json` を前の版と sha256 にすれば、
runner が下げる (Linux も次の switch で戻る)。

### Install-Codex.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する。Windows PowerShell 5.1 と PowerShell 7 の両方で動く書き方にする
- 副作用の無い関数 (固定した版のファイル・package の形・署名・することの決め方・PATH の比べ方と足し方と抜き方・PATH で引かれる codex の種類・前の
  winget のものの見分け・直すことと終了コード・状態の表と締めの行) と、落とす・入れる・PATH・前の winget のものを外す口を偽物に差し替えた流れと、
  展開した package の確かめは `codex/Install-Codex.Tests.ps1` で確かめる。昇格する道と遠くの script を流す道を足さない (試験が `RunAs`・`irm`・`iex`
  の無いことを確かめる)。Linux の pwsh で流す:

  ```sh
  nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/codex/Install-Codex.Tests.ps1
  ```

- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`Codex CLI (GitHub の release の package、`) と、締めの行の文言
  (`→ Install-Codex で入れる`・`→ Install-Codex で揃える`・`→ ※ の手順で直す`) と印 (`昇格した PowerShell では winget が前の Codex CLI (OpenAI.Codex) を外せない`・
  `前に winget で入れた Codex CLI の残りがある`) で分かれる。変えるときは向こうも直す (runner の試験が ps1 の字を突き合わせる)
- 落とす・展開する・署名・PATH・レジストリ・プロセス・winget に触る本物の部分は、実機で `-Check` と、置き場所を一時ディレクトリに向けた本番
  (`-InstallDir`) を打って確かめる

## Cua Driver

`cua-driver/Install-CuaDriver.ps1` と runner の手順 `cua-driver` (order 97) は、Windows の dotfiles 段 2（アプリの画面操作が必要な設定項目）を
Cua Driver ([trycua/cua](https://github.com/trycua/cua) の `cua-driver-rs`、MIT ライセンス) の MCP 経由で Claude Code・Antigravity (`agy`)・Codex CLI の
3 AI 共通に自動操作できるようにする仕組みを揃える (設計文書は dotfiles-private の
`docs/superpowers/specs/2026-12-20-win-cua-driver-mcp-design.md`・`docs/adr/168_win_cua_driver_mcp_*`)。

- 入れて揃えるのはホストの値の `[tools] windowsCuaDriver = true` のマシンだけ。既定は設定グループ `all` のみ `true` で、`almost`・`minimum` では `false`。
  `all` だけの道具 (ほかに `windowsClaudeDesktop`・`windowsOneDriveRemoval`) を入れずに他の全部を入れたい PC は `group = "almost"` を選ぶ ([ホストの値](#ホストの値))
- 固定した版は `win/pins.json` の `tools.cua-driver` (`version` は今は `0.73.7`、`releases.<版>.zip` に SHA-256)。
  GitHub の Release (`cua-driver-rs-v<版>` の `cua-driver-rs-<版>-windows-x86_64-binary.zip`) を落として SHA-256 を検証し、
  6 ファイル (`cua-driver.exe`・`cua-driver-uia.exe`・`cua-cursor-theme.exe`・`cua_driver_sdk.dll`・`cua_driver_node_runtime.node`・`cua_driver_abi.h`) を
  `%LOCALAPPDATA%\Programs\cua-driver` に展開してユーザーの PATH の末尾に足す
- UAC・常駐タスク (`autostart enable`)・AGPL 拡張 (`cua-perception`) は一切導入しない。`cua-driver.exe` 等が動いている間は上書きせず停止して知らせる
- Capability Manifest (`%USERPROFILE%\.config\cua-driver\dotfiles-gui.yaml`) は runner の手順 `cua-driver` が **UTF-8 (BOM なし・LF)** で
  実ユーザーパス展開済みで生成し、記録つきコピー (`%LOCALAPPDATA%\dotfiles\state\cua-driver.deployed.json`) で配置する
  (`windowsCuaDriver = false` のホストでは以前配置した manifest を安全に掃除する):
  - `version: 3`・`expires_after: 1h`・`idle_timeout: 10m`・`resources.desktop.display: true`
  - `resources.apps`: 設定アプリ・Claude Desktop・Link Picker・Orca・T3 Code・T3 Code (Beta)・OneDrive のみをホワイトリスト許可
    (`windows: all`・`terminate: deny`・各エントリは `bundle_id` と `executable` のどちらか一方のみ)
  - `allow.tools` (セッション・読み取り・UI 操作 20 個) / `deny.tools` (`kill_app`・クリップボード・ブラウザ操作・録画・スクリプト実行等 23 個)
- 3 AI への隔離配布 (普段の会話で MCP が常時起動しない形。起動引数は `["mcp", "--direct", "--text-only"]` で UIA ツリーのみ取得、スクリーンショット画像なし、環境変数 4 点で `bounded` + manifest を強制):
  - **Claude Code (`claude-files`)**: `%USERPROFILE%\.claude\agents\pjp-gui-setup.md`（inline `mcpServers.cua-driver-dotfiles` つき subagent）
  - **Antigravity (`agy-files`)**: `%USERPROFILE%\.gemini\config\agents\pjp-gui-setup\agent.md`（inline `mcpServers` つき subagent）
  - **Codex CLI (`codex-config`)**: `%USERPROFILE%\.codex\config.toml` に `[mcp_servers.cua_driver_dotfiles]` を **`enabled = false`** で配置（使用時のみ `codex -c mcp_servers.cua_driver_dotfiles.enabled=true` で有効化）
  - 3 AI 共通の操作レシピ skill `pjp-dotfiles-gui-setup` を `windowsCuaDriver = true` の Windows ホストにのみ配布する
- 使うときの基本手順: `dotfiles check` / `dotfiles apply` の `[段 2: 画面]` ⚠ を確認し、skill `pjp-dotfiles-gui-setup` のレシピに従って subagent / 有効化 Codex から実行し、操作後に必ず `dotfiles check --steps <id>` で検証する

| 打つもの | すること |
| --- | --- |
| `Install-CuaDriver -Check` (PowerShell) | 固定した版・6 ファイル・ユーザー PATH との差を出すだけ (揃っていれば終了コード 0、差があれば 1、入っていなければ 3) |
| `Install-CuaDriver` (PowerShell) | 固定した版へ揃える (入れる・入れ替える・PATH へ足す) |
| `dotfiles apply --steps cua-driver` | `windowsCuaDriver = true` のホストでバイナリ・PATH・Capability Manifest を揃える (`false` のホストは既存 manifest のみ掃除) |

### Cua Driver の新しい版が出たとき

runner の手順 `pin-updates` が `trycua/cua` の `^cua-driver-rs-v(\d+\.\d+\.\d+)$` のみを公開から 7 日猶予で監視して知らせる。上げるときは:

1. 公開から 7 日以上たった `cua-driver-rs-v<版>` の release notes と `SHA256SUMS` を確認し、zip (`cua-driver-rs-<版>-windows-x86_64-binary.zip`) の実測 SHA-256 と一致すること、6 ファイル構成・`--text-only`・環境変数 4 点の仕様変更が無いことを確かめる
2. `win/pins.json` の `tools.cua-driver` (`releases.<版>.zip` に SHA-256、`version`) と上の「今は」を新しい版にする
3. `cua-driver/Install-CuaDriver.Tests.ps1` と `win/runner` のテストを流して PR を出す
4. merge したら、入れるマシンで `dotfiles --self-update apply --steps cua-driver` を流す (`cua-driver.exe` が動いていれば終えてから `Install-CuaDriver`)

見送るとき: `win/cua-driver/skipped-versions.txt` に「版 理由」を 1 行足して commit する。

### Install-CuaDriver.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する。Windows PowerShell 5.1 と PowerShell 7 の両方で動く書き方にする
- 副作用の無い関数と偽物差し替えの流れ (SHA-256 不一致で置かない・起動中保護・6 ファイル検証・昇格や常駐なし) は `cua-driver/Install-CuaDriver.Tests.ps1` で確かめる:

  ```sh
  nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/cua-driver/Install-CuaDriver.Tests.ps1
  ```

## sshd

`openssh/Install-Sshd.ps1` は、Windows に sshd (OpenSSH Server) を入れ、Tailscale (tailnet) と localhost からだけ、鍵でだけ SSH で入れるように
する (dotfiles-private の ADR 078 (`docs/adr/078_win_sshd_tailscale_*`))。iPhone の Herdr のアプリや hc (`hc machine add`) が、この PC の herdr-core に
SSH で直につなぐのに使う (Herdr のアプリは各マシンの herdr-core に SSH でつなぎ、Tailscale SSH のサーバーに Windows はなれない)。

- 入れるのは runner の手順 `sshd` で、ホストの値の `[tools] windowsSshd = true` のマシンだけ。PC に外から入る口を開ける。既定は
  グループ all だけ true (minimum では入れるホストが書く。[ホストの値](#ホストの値))。入る経路の Tailscale も入れる
  ([Tailscale](#tailscale))。sshd は dotfiles が固定した OpenSSH の MSI に足すので、OpenSSH を固定した版に入れ替える switch
  (`windowsOpenssh`) も on にする ([OpenSSH](#openssh))。入れるホストは、dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` に書く
  (鍵の例は作り物。実機の鍵と IP は dotfiles-private に書く):

  ```toml
  [tools]
  windowsOpenssh = true
  windowsTailscale = true
  windowsSshd = true

  [sshd]
  # 入れる端末の公開鍵。authorized_keys の 1 行を 1 つの文字列で書く (書かなければ dotfiles は鍵を置かない。[] なら 0 本で、誰も入れない)
  authorizedKeys = [
    'from="100.64.0.1,fd7a:115c:a1e0::1" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI... phone (Herdr)',
  ]
  ```

- sshd は、dotfiles が winget で固定した OpenSSH (`Install-OpenSSH.ps1` が入れる `C:\Program Files\OpenSSH`。[OpenSSH](#openssh)) の MSI に、Server の
  機能を足して入れる。Windows の機能 (System32) の OpenSSH Server とは二重にしない (入っていれば揃えずに止まり、外し方を出す)
- false に戻しても runner は消さない (見なくなるだけ)。止め方・消し方は[後述](#sshd-を止める外す)

### sshd で揃えるもの

| もの | 揃える形 |
| --- | --- |
| server | OpenSSH の MSI の Server の機能。入っている版と同じ版の MSI を `winget download` で取り直し (winget が manifest の sha256 と照らす)、`msiexec /i <MSI> ADDLOCAL=Client,Server` で足す (同じ ProductCode なので保守の install)。保守の install は、入れたときに登録した MSI の名前 (`HKLM:\SOFTWARE\Classes\Installer\Products\<詰めた ProductCode>\SourceList` の `PackageName`。winget で入れた版なら `OpenSSH-Win64-v<版>.msi`) で原本を探すので、`winget download` が別の名前で保存した MSI をその名前に写してから渡す (違う名前のままだと 1603 で落ちる)。落とした MSI の製品がこの PC に入っていない・`PackageName` が読めない・PackageCode が入れたときと違う (同じ版を作り直した MSI) ときは、msiexec を流さずに止まる。Windows Installer の手元の写しは cab が抜かれているので、ProductCode だけでは足せない。MSI は管理者と SYSTEM だけが読み書きできるディレクトリ (`C:\ProgramData\dotfiles-sshd-msi-<毎回新しい GUID>`) に落とし、msiexec の後に消す (利用者の権限で動くものが、msiexec の前に差し替えられない。名前を毎回新しくし、在る名前には作らないので、利用者が前もって置いたディレクトリやジャンクションも使わない) |
| `C:\ProgramData\ssh\sshd_config` | dotfiles が書く中身 (下の表)。違えば (先頭に BOM が付いているときも) `sshd_config.dotfiles-bak-<日時>` に退避し、一時ファイルから差し替える (書けずに消えたままにならない)。MSI は Server を足した時点で sshd を起こし、sshd は sshd_config が無ければ既定 (パスワードでも入れる) を写すので、server を足す前に書いておく |
| Windows Firewall | 拒否の規則を 3 つ置き (グループ `dotfiles (sshd)`。下の表。tailnet から開けるポートがあれば、ポートごとに 2 つ足す。[tailnet から開けるポート](#tailnet-から開けるポート))、22 番を許す受信の規則 (MSI が作る `OpenSSH SSH Server Preview (sshd)` など) を無効にする |
| `C:\ProgramData\ssh\administrators_authorized_keys` | 管理者のユーザーの鍵の置き場 (Win32-OpenSSH は管理者の鍵をユーザーの `.ssh` から読まない)。鍵の写し (下の「鍵の置き方」) があれば、その中身どおりに書く (写しに無い鍵は消す。元は `.dotfiles-bak-<日時>` に退避する)。写しが無ければ中身に触らず、ファイルが無ければ空で作る。どちらも、読み書きできるのを管理者と SYSTEM だけにする (Microsoft の文書の `icacls` と同じ形を、表示の言語によらない SID で書く) |
| サービス `sshd` | 自動で起こし、動かす。sshd_config を書き直したら起こし直す (つないでいる SSH が切れることがある) |

sshd_config の中身 (`Install-Sshd.ps1` の `Get-SshdConfigText`):

| 設定 | わけ |
| --- | --- |
| `PubkeyAuthentication yes`・`PasswordAuthentication no`・`KbdInteractiveAuthentication no`・`AuthenticationMethods publickey` | 鍵だけで入れる |
| `AllowUsers <ユーザー>` | 入れるのはホストの値の `[sshd] allowUsers` のユーザー (書いていなければ、スクリプトを流したユーザー (小文字)) だけ。接続元はここに書かず、下の `Match Address` で絞る (下の注)。最初の `Match` より前に書く (後ろに書くと Match の中に入る)。`allowUsers = []` なら代わりに `DenyUsers *` (引数の無い `AllowUsers` は sshd が起動しない) |
| `Match Address *,!100.64.0.0/10,!fd7a:115c:a1e0::/48,!127.0.0.1,!::1` の `DenyUsers *` | 入ってよい送り元 (ホストの値の `[sshd] allowFrom`。書いていなければ tailnet と localhost。左は既定の形) の外から来たら、誰も入れない。sshd はログインのたびに Match を当ててから AllowUsers・DenyUsers を見る。`Match Group administrators` より前に置く。`allowFrom = []` なら `Match Address *` (どこから来ても入れない) |
| `ListenAddress` は書かない | Tailscale の IP に縛ると、起動のときに Tailscale の IP がまだ無いと sshd が落ちる。入れる元は Match Address の DenyUsers と拒否の規則で絞る |
| `Match Group administrators` の `AuthorizedKeysFile __PROGRAMDATA__/ssh/administrators_authorized_keys` | Win32-OpenSSH の既定のまま (管理者の鍵は ProgramData から読む) |
| `Subsystem sftp sftp-server.exe` | 既定のまま (`hc machine add` が hc を入れるときの scp が使う) |

sshd が読むファイル (sshd_config・administrators_authorized_keys) のコメントは ASCII にする (sshd は設定を byte のまま読む。BOM も付けない)。

AllowUsers に `<ユーザー>@<CIDR>` を書かない: Win32-OpenSSH は sshd_config を読んだ後、`AllowUsers`・`DenyUsers`・`AllowGroups`・`DenyGroups` の語ごとに、
最初の `/` を `\` に替える (`domain/user` を `domain\user` と読むため。`PowerShell/openssh-portable` の `servconf.c` の `parse_server_config` の
`WINDOWS` の分岐)。`<ユーザー>@100.64.0.0/10` は `<ユーザー>@100.64.0.0\10` になって CIDR として読めず、文字のパターンとしても当たらないので、tailnet
からのログインを全部断る (Windows の `sshd -T` に `\10`・`\48` で出る。OpenSSH の Operational のログには `not allowed because not listed in AllowUsers`。
`/` の無い `127.0.0.1`・`::1` は当たる)。Linux の sshd は CIDR をそのまま読むので、Linux の `sshd -G` では見つからない。`Match Address` の CIDR は
この読み替えを通らないので、接続元はそこで絞る。鍵の行の `from="…"` も読み替えを通らない (sshd が鍵の行から直に読む)

拒否の規則 (どれも受信・拒否・すべてのプロファイル。block は allow より強いので、Tailscale が入れる許可 `Tailscale-In` (Tailscale の IP 宛てを
全ポートで許す) や、MSI が有効に戻す 22 番の許可があっても効く):

| 名前 (`Name`) | 拒否するもの | わけ |
| --- | --- | --- |
| `dotfiles-sshd-tailnet-tcp` | 宛先が tailnet のアドレス (100.64.0.0/10・fd7a:115c:a1e0::/48) の TCP のうち 22 番 (と、ホストの値で開けるポート) 以外 | tailnet の ACL を誤っても (既定の allow all のままでも)、tailnet からは 22 番 (と開けるポート) にしか届かない。Taildrop でこの PC へ送るのも止まる |
| `dotfiles-sshd-tailnet-udp` | 宛先が tailnet のアドレスの UDP (全ポート) | 同じ |
| `dotfiles-sshd-outside-tcp22` | 接続元が tailnet と localhost の外 (LAN・WSL・Hyper-V など) の TCP の 22 番 | MSI の許可は Private のネットワークの全部から 22 番を許し (家の Wi-Fi を Private にしていると LAN からも開く)、OpenSSH の修復や上げ直しのたびに有効へ戻る。拒否の規則なら作り直されても効く |

- 規則はアドレスで絞る (インターフェイスで絞らない)。Tailscale-In と同じく宛先のアドレスで決まり、Tailscale を入れる前から置ける
- tailnet から来る ICMP (ping) は止めない。この PC から出ていく通信の戻り (MagicDNS の答えなど) は、受信の規則に当たらない
- 規則が揃っているかは、アドレスを数の区間にそろえて比べる (Windows は 100.64.0.0/10 を 100.64.0.0/255.192.0.0 と返し、範囲をサブネットの形で返す
  こともある)。program・サービス・インターフェイスで絞られた規則は、sshd に効かないことがあるので揃っていない扱い
- 22 番を許す受信の規則のうち、無効にするのは sshd.exe の規則とポートが 22 番だけの規則。22 番とほかのポートを並べた手の規則は、ほかのポートまで
  閉じないよう残し、※ で添える (22 番は拒否の規則が止める)
- Windows Firewall を読めないときは「無い」と読まず、その行を ⚠ で「読めない (<落ちたコマンド>: <理由>)」にする。拒否の規則 (`Get-NetFirewallProfile`・
  `Get-NetFirewallRule`) と 22 番の許可 (COM の `HNetCfg.FwPolicy2`) は別に読むので、片方が落ちても、もう片方の行は出る
- 拒否の規則が効くのは Windows Firewall が有効なときだけ。3 つのプロファイルのどれかが無効か、グループ ポリシーがローカルの規則を止めている
  (`AllowLocalFirewallRules` が False) と、`Install-Sshd` は揃えずに止まる (有効にするのは人)

### 鍵の置き方

鍵の足し引きは、dotfiles-private のホストの値でする。端末の足し引きが dotfiles-private の PR に残る。書く所は Windows のホストの値
(`win/hosts/<ユーザー>@<PC>.toml`) の `[sshd] authorizedKeys` ([ホストの値](#ホストの値)) で、写しを置くのは runner の手順 `sshd` (`dotfiles apply`)。

1. 端末で鍵を作る (iPhone の Herdr のアプリは、アプリの中で鍵を作って公開鍵を出す)
2. 公開鍵の行の先頭に `from="<端末の Tailscale の IP (IPv4 と IPv6 を , でつなぐ)>"` を付け、上の list に足して PR を出す (鍵が漏れても、
   その端末の IP からしか使えない。IP は Tailscale の管理画面か `tailscale status` で見る。CIDR の `/` は使わない)
3. merge したら、Windows で `dotfiles --self-update apply` (dotfiles-private の clone を進めてから
   流す。鍵だけなら `dotfiles --self-update apply --steps sshd`) を流す。Windows の `%LOCALAPPDATA%\dotfiles\sshd\authorized_keys` に写しが置かれ (中身が同じなら書かない)、
   `Install-Sshd -Check` が写しとの差を ⚠ で出す。写しの鍵は全部、※ の行にコメントと鍵の種類と指紋 (`ssh-keygen -l` と同じ `SHA256:…`) で出る
   (runner の `-Check` は管理者でなく、今の鍵のファイルを読めないので、足す鍵と消す鍵には分けない。管理者の PowerShell の `-Check` は分けて出す)
4. ※ の行に覚えのない鍵が無いのを見てから、PowerShell の `Install-Sshd` で揃える
   (UAC の確認が 1 回出る)。端末を失くしたら、その行を消して同じ手順を流し、Tailscale の管理画面からも端末を消す

- `dotfiles check` は、写しがホストの値と違えば `sshd` の手順に「鍵の写しが … → apply で置く」の行を出す (その下の sshd の行は、写しの今の中身で
  確かめた結果)。`dotfiles apply` は写しを置いてから `-Check` を流すので、鍵を足した後は「揃っていない → Install-Sshd」を出す (runner は揃えない)
- 写しの頭には、runner が書いた印の行 (`# dotfiles-keys-from: runner`) がある (前に WSL の setup の写しと見分けた名残。`Install-Sshd` は読み飛ばす)。
  `Install-Sshd` は、鍵が 0 本・写しが無い・読めない行の案内を、いつも TOML の値と `dotfiles apply` で出す

- 写しは利用者が書けるファイル (administrators_authorized_keys は管理者でないと書けないので、間に挟む)。sshd は写しを読まない
- `authorizedKeys` が null (既定。TOML では書かない) のホストでは写しを置かず (前に置いた写しは消す)、`Install-Sshd` は鍵の中身に触らない (鍵は管理者のメモ帳などで
  `administrators_authorized_keys` に手で書く。権限だけ揃える)
- 管理者でない PowerShell (runner) の `-Check` は administrators_authorized_keys を読めないので、揃えたときに書いた中身の sha256 の記録
  (`%LOCALAPPDATA%\dotfiles\sshd\deployed.json`) と比べる。管理者の PowerShell で `Install-Sshd -Check` を打つと、中身そのものと比べる
- 鍵が 0 本でも揃っている扱い (※ で、誰も入れないと添える)。from= の無い鍵は ※ で本数を添える

### ユーザーと送り元

sshd_config の `AllowUsers` に書くユーザーと、入ってよい送り元 (`Match Address` の否定に並べる相手のアドレス) は、
Windows のホストの値の `[sshd] allowUsers`・`allowFrom` に書く ([ホストの値](#ホストの値))。ホストごとの値なので、ユーザー名と端末の IP は
dotfiles-private にだけ置く。

| ホストの値 | `allowUsers` | `allowFrom` |
| --- | --- | --- |
| 書かない (null) | 既定: `Install-Sshd` を流したユーザー (小文字) | 既定: tailnet (`100.64.0.0/10`・`fd7a:115c:a1e0::/48`) と localhost (`127.0.0.1`・`::1`) |
| `[]` | 誰も入れない (`AllowUsers` の代わりに `DenyUsers *`) | どこからも入れない (`Match Address *`) |
| list | そのユーザーだけ (英小文字・数字・`. _ -` の名前) | そのアドレスからだけ (IPv4・IPv6 のアドレスか CIDR。CIDR は範囲の頭のアドレスで書く。長さは 32 と 128 まで) |

1. 値を書いて (鍵と同じく dotfiles-private の PR)、merge したら Windows で `dotfiles --self-update apply --steps sshd` (dotfiles-private の clone を進めてから流す) を流す。
   runner の手順 `sshd` が、鍵の写しの後に `%LOCALAPPDATA%\dotfiles\sshd\allow.json` へ写しを置き (中身が同じなら書かない。どちらも書かなければ
   消す)、`Install-Sshd -Check` が、写しの値で作る sshd_config との差を ⚠ で出す
2. `Install-Sshd -Check` は、使う値をいつも ※ の行に出す (`※ AllowUsers: alice (ホストの値)`・`※ 送り元: … (ホストの値に書いていない。既定: tailnet と
   localhost)`)。覚えのない値が無いかを見てから、PowerShell の `Install-Sshd` で揃える (UAC の確認が 1 回出る。sshd を起こし直す)。管理者で起動し直した
   子にも写しの場所を渡し、子は書いたユーザーと送り元をログに出す

- 写しは JSON (`version`・`note`・`allowUsers`・`allowFrom`。書かない欄は null)。runner だけが書き、`Install-Sshd` は手で打たれたときも既定で読む
  (引数で値を渡すだけにすると、手で打つ `Install-Sshd` が値を知らず、既定に書き戻す)。写しを手で書き換えて読めない値があると、`Install-Sshd` は揃えずに
  1 で止まり、読めない値と、ホストの値を直して `dotfiles apply` を流し直す締めの行を出す
- 既定と同じ値 (ユーザー 1 人と、既定の送り元を同じ並びで) を書いたときの sshd_config は、書かないときと 1 バイトも違わない (揃えたときの記録も同じ)。
  値を書かないホストから同じ値に移しても、`Install-Sshd` を流し直さずに済む
- 送り元の値は sshd_config の `Match Address` にだけ効き、拒否の規則 ([sshd で揃えるもの](#sshd-で揃えるもの) の表) には混ぜない。拒否の規則の `LocalAddress` は、この PC の側の tailnet の
  アドレス (送り元とは別の意味) で、`dotfiles-sshd-outside-tcp22` は tailnet と localhost の外から来る 22 番を止めたまま。送り元の値で絞れるのは
  tailnet と localhost の中で、外を含む値には ※ で「拒否の規則が止めるので、sshd に届かない」と添える。22 番でないポートの送り元は、次の
  [tailnet から開けるポート](#tailnet-から開けるポート) の値で、`[sshd] allowFrom` とは別に書く

### tailnet から開けるポート

拒否の規則 `dotfiles-sshd-tailnet-tcp` は、tailnet から来る TCP を 22 番のほかは全部止める。ほかのポートを tailnet の決まった端末にだけ開けるには、
Windows のホストの値の `[sshd.tailnetTcpPorts]` に、ポートと、そのポートに届いてよい送り元を書く ([ホストの値](#ホストの値))。ホストごとの値なので、
実機のポートと端末の IP は dotfiles-private にだけ置く (下の例は作り物)。

```toml
[sshd.tailnetTcpPorts]
8443 = ["100.64.0.10", "fd7a:115c:a1e0::10"]   # この端末の Tailscale の IPv4 と IPv6 からだけ、TCP の 8443 番に届く
```

`Install-Sshd` は、開けるポートごとに拒否の規則を 2 つ足し、`dotfiles-sshd-tailnet-tcp` の拒否するポートから外す (どれもグループ `dotfiles (sshd)`):

| 名前 (`Name`) | 拒否するもの |
| --- | --- |
| `dotfiles-sshd-tailnet-tcp` | 宛先が tailnet のアドレスの TCP のうち、22 番と開けるポート以外 (表示の名前にもポートを並べる) |
| `dotfiles-sshd-tailnet-tcp<ポート>` | そのポートに来る TCP のうち、tailnet のうち送り元でないアドレスから来るもの (宛先は問わない。Tailscale が落ちている間に、CGNAT の 100.64.0.0/10 を使う LAN から LAN の側のアドレスへ来るものも止める) |
| `dotfiles-sshd-outside-tcp<ポート>` | そのポートに来る TCP のうち、tailnet と localhost の外 (LAN・WSL・Hyper-V など) から来るもの (`dotfiles-sshd-outside-tcp22` と同じ範囲) |

- 開けたポートに届くのは、書いた送り元と localhost からだけ。許可の規則は足さない (Tailscale が入れる許可 `Tailscale-In` が、この PC の tailnet の
  アドレス宛てを全ポートで許している)。アプリが自分で作る許可の規則 (送り元を Any にして、Private のネットワークに開けるものなど) には触らない。
  拒否は許可より強いので、その許可が残っていても、作り直されても、LAN からは届かない
- 書いた送り元のほかの tailnet の端末から届かないのは、Tailscale の ACL を誤っても同じ (ACL と Windows Firewall の二重の守り)。届くには、Tailscale の
  ACL でもそのポートを許す (tailnet の ACL は dotfiles では扱わない)
- 送り元が tailnet の全部を覆うポートは、`dotfiles-sshd-tailnet-tcp<ポート>` を置かない (止める tailnet のアドレスが無い)
- 送り元は tailnet (`100.64.0.0/10`・`fd7a:115c:a1e0::/48`) の中のアドレスか CIDR (書き方は `[sshd] allowFrom` と同じ) を 1 つ以上。外のアドレスは
  `dotfiles-sshd-outside-tcp<ポート>` が止めるので書けない。ポートは頭に 0 を付けない 10 進の 1〜65535 で、22 は書けない (22 番は tailnet の拒否の
  規則に初めから穴があり、送り元は `[sshd] allowFrom` で絞る)。書けない値は runner がホストの値を読む時点で止める
- runner の手順 `sshd` が、ユーザーと送り元の写しの後に `%LOCALAPPDATA%\dotfiles\sshd\tailnet-tcp-ports.json` へ写しを置き (中身が同じなら書かない。
  書かなければ消す)、`Install-Sshd` は手で打たれたときも既定で読む (管理者で起動し直した子にも場所を渡す)。写しは JSON (`version`・`note`・
  `tailnetTcpPorts`。ポートの小さい順の `port` と `from`)。ユーザーと送り元の写し (`allow.json`) とは別のファイルなので、ポートを書かないホストの
  `allow.json` は変わらない。写しを手で書き換えて読めない値があると、`Install-Sshd` は規則を比べず、揃えずに 1 で止まる
- `Install-Sshd -Check` は、開けるポートと送り元をいつも ※ の行に出し (`※ tailnet から開けるポート: TCP 8443 (送り元: 100.64.0.10・…) (ホストの値)`)、
  規則が写しの値と違えば作り直す規則を、外したポートの規則が残っていれば要らない規則を ⚠ で出す。揃えるのは PowerShell の `Install-Sshd` (UAC。
  sshd_config が変わらなければ sshd は起こし直さない)
- 揃える順は、開けるポートの規則 → 元の 3 つ → 要らなくなった規則を消す。穴を開ける前にそのポートの拒否を置き、閉じるときは
  `dotfiles-sshd-tailnet-tcp` で塞いでからポートの規則を消す。形の違う規則は、新しい規則を仮の名前 (`<名前>.dotfiles-new`) で作ってから前の規則を
  消し、名前を替える (前の規則を消してから作ると、作るのに落ちたときに規則が無いまま止まる。仮の名前で作れば、落ちても前の規則が残る)。
  途中で止まって残った仮の名前の規則は、次に揃えるときに消す
- グループ `dotfiles (sshd)` の規則のうち、dotfiles が付ける形の名前 (`dotfiles-sshd-` の後ろが英小文字・数字・`-` だけ。仮の名前は後ろに
  `.dotfiles-new`) で今の形に無いもの (開けるポートから外したポートの規則・仮の名前の規則) は、要らない規則として消す。形の外の名前は消さない
  (`Remove-NetFirewallRule -Name` は `* ? [ ]` を wildcard と読むので、`dotfiles-sshd-*` のような名前で消すと、22 番を止める規則まで消える)
- `[sshd.tailnetTcpPorts]` を書かない (空の表も) ホストの拒否の規則は、開けるポートを持つ前と 1 バイトも違わない (揃え直さずに済む)

### sshd を入れる・揃える

| 打つもの | すること |
| --- | --- |
| `Install-Sshd -Check` (PowerShell) | 差を出すだけ。揃っていれば終了コード 0、sshd が入っていなければ 3、ほかの差があれば (先に直すことがあって揃えられないときも) 1 |
| `Install-Sshd -IfMissing` (PowerShell) | sshd が入っていなければ入れて揃える (UAC の確認が 1 回出る)。入っていれば `-Check` と同じ |
| `Install-Sshd` (PowerShell) | 揃える (直すことがあるときだけ UAC の確認が 1 回出る) |
| `dotfiles apply` (runner の手順 `sshd`。order 96。`windowsSshd` のマシンだけ) | 鍵の写しとユーザーと送り元の写しを置いてから `-Check` を流し、sshd が入っていなければ `-IfMissing` で入れて揃える (UAC の確認が出る)。入っていてずれていれば ⚠ で知らせる (揃えはしない) |

- runner はずれを揃えない。揃えるには UAC の確認が要り (外の端末から流すと、押す人がいないまま待つ)、sshd を起こし直すと、つないでいる SSH が
  切れることがあるため
- 揃える順は、拒否の規則 (中の順は [tailnet から開けるポート](#tailnet-から開けるポート)) → sshd_config → 鍵 → server → 22 番の許可を無効にする → ssh-agent → サービス。MSI は Server を足した時点で sshd を起こし、
  22 番の許可も作るので、その前に拒否の規則と sshd_config と鍵を置く (sshd は最初から dotfiles の設定で起き、LAN からの 22 番は拒否の規則が止める)
- sshd_config は、書き換える前に作った中身を `sshd -t` で試す (`Invoke-SshdConfigTest`)。書くのと同じ中身の一時のファイルと、使い捨てのホストの鍵 (ed25519。
  `-h` で渡すので、sshd は既定のホストの鍵を読まず、ホストの鍵がまだ無い・読めないことを設定の誤りと取り違えない) を、管理者だけが書ける
  `%ProgramData%\ssh` に置き、試した後に消す (利用者が書ける TEMP などに置くと、試してから書くまでの間に差し替えられる)。断られたら書き換えず・起こし直さずに
  1 で止まり、`[管理者]` の行に sshd -t の出力を出す (今の sshd_config と sshd はそのまま)。sshd.exe がまだ無い (server を足す前) ときは試せないと出して書く。
  中身が今と同じなら試さない
- MSI を流すと ssh-agent のサービスが自動・実行中に戻りうるので、`Install-OpenSSH` と同じく停止・無効に戻す (1Password の agent と pipe を取り合う)
- 揃える前に人が直すこと (OpenSSH が無い・Windows の機能の OpenSSH Server がある・ユーザーと送り元の写しの読めない値・AllowUsers に書けない
  ユーザー名・鍵の写しの読めない行・拒否の規則が効かない Windows Firewall のプロファイル・サービスの無い `sshd.exe`) があれば、揃えずに 1 で止まり、
  締めの行と ※ で直し方を出す (runner もその直し方を出す)
- SSH の会話の中 (`SSH_CONNECTION` がある) で揃えるときは、sshd を起こし直さない (起こし直すと会話ごと切れ、止めてから起こす間に落ちると sshd が
  止まったままになる)。書き直した sshd_config を効かせるには、PC の管理者の PowerShell で `Restart-Service sshd` を打つ
- 管理者で起動し直した子の思わぬ失敗も、親が `[管理者]` の行で出す (子の窓はすぐ閉じる)
- OpenSSH を上げる・下げるとき (`Install-OpenSSH`) は Server も一緒に入れ直す。上げ直した MSI は 22 番の受信の許可を有効に戻し、サービスを作り直す
  ので、終わったら `Install-Sshd` で揃える (その間も、LAN からの 22 番は拒否の規則が止める)。入れ替えると SSH の会話が切れるので、`Install-OpenSSH` は
  `sshd-session` (sshd の会話) も動いているものに数え、閉じるよう出して止まる (`-Force` で進む)

守れないこと (dotfiles-private の ADR 078):

- 配った `Install-Sshd.ps1` と鍵の写し (ユーザーと送り元の写し・tailnet から開けるポートの写しも) は、利用者が書けるファイル。同じユーザーの権限で
  動く悪いコードは、UAC の確認より前にそれらを書き換えられる (repo のほかの `Install-*.ps1` と同じ形。UAC は守りの境ではない)。揃える前の ※ の行
  (写しの鍵の全部・使うユーザーと送り元・開けるポートと送り元) に、覚えのない値が無いかを見る
- 送り元のアドレスで絞っているので、100.64.0.0/10 を使う LAN (ISP の CGNAT の内側など) からは、拒否の規則と Match Address を通る。残る壁は鍵と `from=`

### Herdr のアプリと hc からつなぐ

- Windows の管理者のユーザーで SSH で入ると、その会話は昇格する (UAC の確認なしに管理者になる)。昇格した SSH の会話から herdr-core を起こすと、
  同じユーザーのデスクトップの会話をふさぎうるので、herdr-core は SSH からは起こさない。つなぐ前に、この PC で Herdr (herdr-app) を開いたままにして
  おく (か、ふつうのデスクトップの端末で `hc server start`。SSH の会話では打たない)。ログオンのたびに core を起こしておくなら、ホストの値の `[herdr] coreAtLogon`
  ([ログオンのときに hc の core を起こす](#ログオンのときに-hc-の-core-を起こす))。スリープしているとつながらない
- ただし、だれもログオンしていない間は、herdr-core は SSH から起き、後でログオンした herdr-app がつなげなくなる。SSH で入れる PC では、ホストの値に
  `[herdr] denySshCoreStart` も書く ([SSH からは hc の core を起こせないようにする](#ssh-からは-hc-の-core-を起こせないようにする)。ログオンするまで
  hc と Herdr のアプリからはつながらなくなる)
- 既定の shell (cmd.exe) のままでつながる。hc は Windows の相手に `cmd /d /c "if exist .\AppData\Local\Programs\herdr-core\herdr-core.exe (…)"` の形で、
  ホームからの相対パスで herdr-core を呼び、`hc connect` は sh・cmd・PowerShell で同じに読める形にしてある (`DefaultShell` を変えない)
- OpenSSH 10.4.0.0 は、SSH の会話の PATH にユーザーの PATH (HKCU) が入らない (Win32-OpenSSH の既知の不具合)。hc は PATH を使わないので当たらない。
  Herdr のアプリが `hc` を名前で呼んで見つからないと言うときは、これを疑う
- つなぐ先は、この PC の Tailscale の IP (か MagicDNS の名前) と Windows のユーザー名 (小文字)。Herdr のアプリは Tailscale の端末を候補に出す
- tailnet の ACL・古い端末の整理・端末の承認 (device approval) は Tailscale の管理画面でする (dotfiles では扱わない)

### sshd を止める・外す

- 止める: 管理者の PowerShell で `Stop-Service sshd` と `Set-Service sshd -StartupType Disabled` (switch を false にしてから。true のままだと
  `Install-Sshd -Check` が ⚠ を出す)
- 外す: 同じ版の MSI を `winget download --id Microsoft.OpenSSH.Preview --version <ssh.exe の版> --download-directory <場所>` で取り、管理者の
  PowerShell で `msiexec /i <MSI> REMOVE=Server /qn` を打つ。拒否の規則は `Remove-NetFirewallRule -Group 'dotfiles (sshd)'` で消す。
  `C:\ProgramData\ssh` (sshd_config・host の鍵・administrators_authorized_keys) は MSI の外なので残る

### Install-Sshd.ps1 を書くときの注意

- `dotfiles.ps1` と同じく **BOM 付きの UTF-8** で保存する
- 副作用の無い関数 (sshd_config の中身 (ユーザーと送り元を渡した形と、既定の値で前の中身と 1 バイトも違わないこと)・送り元の検め・ユーザーと送り元の
  写しの読み方と使う値の決め方・鍵の行の読み方と指紋・administrators_authorized_keys の中身・Windows Firewall のアドレスの区間と規則の比べ方・
  外のアドレスが tailnet と localhost のちょうど補集合か・効かないプロファイル・22 番を許す受信の規則の選び方・例外を 1 行にする形・鍵のファイルの権限・
  winget download と msiexec の引数・判定と状態の表・tailnet から開けるポートの写しの読み方と送り元の検め・開けるポートの拒否の規則 (前と 1 バイトも
  違わない 3 つ、送り元でない tailnet のアドレスが送り元と合わせて tailnet をちょうど覆うこと)・要らない規則の選び方) と、
  BOM の見分けと一時ファイルからの差し替え、管理者の段の拒否の規則の揃え方 (作る順・仮の名前で作り直す形・作るのに落ちたとき。規則の cmdlet を偽物に
  替えて流す) は `openssh/Install-Sshd.Tests.ps1` で確かめる。Linux の pwsh で流すので
  Windows には触らない。PATH に sshd があれば、作る sshd_config を `sshd -G` で読ませ、Match Address の CIDR の書き方の誤り (sshd が起動しなくなる) を
  ここで見つけ、使い捨ての host 鍵で `sshd -T -C` を流して、どこから来たときに `DenyUsers *` が付くかを見る (Match Address の照らし方は Windows の
  sshd も同じ)。書き換える前の試し (`Invoke-SshdConfigTest`) も本物の sshd で流し、作った中身が通り、改行で割れた中身が断られることを見る。Win32-OpenSSH が AllowUsers の `/` を `\` に替えることは Linux の sshd で再現しないので、AllowUsers などの語に `/` が無いことを別に
  見る (CI は `nixpkgs#openssh` を足して流す):

  ```sh
  nix shell nixpkgs#powershell nixpkgs#openssh -c pwsh -NoProfile -File win/openssh/Install-Sshd.Tests.ps1
  ```

- 外から読んだ値 (ユーザーと送り元の写しの JSON・レジストリ・MSI) を検める正規表現は、`$` でなく `\z` で終える (.NET の `$` は末尾の改行の前でも
  当たる。写しの JSON に `"alice\n"` と書くと `$` で終える検めは通し、sshd_config の行が割れて sshd が起動しなくなる)。runner の検め (`runner/src/host.rs`) と
  同じ例 (末尾の改行) を両方の試験に置く
- runner の `runner/src/steps/ps1.rs` は、終了コードと、状態の表の見出し (`sshd (OpenSSH Server`) と、締めの行の文言
  (`→ Install-Sshd で揃える`・`→ Install-Sshd -IfMissing で入れる`・揃える前に人が直すことの文言) で分かれる。変えるときは向こうも直す
- tailnet から開けるポートの写しの形と送り元の検めは、runner (`runner/src/steps/sshd_ports.rs`・`runner/src/host.rs`) と結ばれている。写しの見本
  (`openssh/fixtures/tailnet-tcp-ports.json`) と送り元の例 (`openssh/fixtures/tailnet-senders.json`) を、runner の試験と `Install-Sshd.Tests.ps1` の
  両方が読む (runner の写しが見本と 1 バイトも違わないこと・送り元の例に同じ答えを返すこと)。形や検めを変えるときは、見本を直して両方の試験を流す
- Herdr を開いたままにする案内は、入れ終えたときに ps1 が 1 行出す (runner は重ねて出さない)
- 管理者でない PowerShell (runner の `-Check`) では、`Get-NetFirewallPortFilter -All` が PermissionDenied で落ちる (`Get-NetFirewallProfile`・
  `Get-NetFirewallRule -Name`・規則からパイプで引く filter は通る)。22 番を許す受信の規則は COM (`HNetCfg.FwPolicy2` の `Rules`) で読み、無効にするのも
  COM の規則の `Enabled` で書く (COM の規則は `Get-NetFirewallRule` の `Name` を持たない)。規則ごとに `Get-NetFirewallPortFilter` を引く形は、管理者で
  なくても通るが、有効な受信の許可に絞っても 10 秒を超え、毎回の apply に乗る
- サービス・ファイル・権限・Windows Firewall・winget・msiexec に触る本物の部分は、実機で `-Check` と本番を打って確かめる

## OpenTofu

Windows dotfiles に宣言的な設定削除 → 自動撤去 (uninstall) を取り入れるための **OpenTofu + 自前 Go Provider (`terraform-provider-windotfiles`) + 補助 CLI (`dotfiles`) ハイブリッド層** (設計経緯・ADR は dotfiles-private の `docs/adr/180_win_tofu_provider_hybrid_*` と `docs/superpowers/specs/2026-12-25-win-tofu-provider-hybrid-design.md`)。

### 構成

- `opentofu/Install-OpenTofu.ps1`: OpenTofu `v1.13.12` (SHA-256 固定・公開 7 日猶予遵守) を `%LOCALAPPDATA%\Programs\opentofu\tofu.exe` へ配置し、ユーザー PATH に追加 (UAC なし)。
- `tofu/provider/`: 純 Go (`CGO_ENABLED=0`) の自前 Provider (`registry.opentofu.org/pollenjp/windotfiles` v0.1.0)。ローカル `filesystem_mirror` (`%LOCALAPPDATA%\dotfiles\tofu\mirror\`) から完全オフライン解決する。Provider バイナリ更新時は `TF_DATA_DIR` のキャッシュと `.terraform.lock.hcl` の `windotfiles` ブロックのみを安全に再初期化する。
  - 事前ビルド配布 (key12 Pre-release): 手順 `tofu-provider` (order 88) は、clone の `win/tofu/provider/release-key-paths.txt` から算出した 40 字 key に合う GitHub Pre-release `win-tofu-provider-<key12>` ([`.github/workflows/win-tofu-provider-release.yml`](../.github/workflows/win-tofu-provider-release.yml) が純 Go ビルド・SLSA attestation 付きで公開。gate は repo 変数 `WIN_TOFU_PROVIDER_PUBLISH=true` または `main` での手動 `workflow_dispatch` の `publish=true`、来歴確認は `gh attestation verify terraform-provider-windotfiles.exe -R pollenjp/dotfiles`) から `terraform-provider-windotfiles.exe` と `.sha256` を優先取得し、SHA-256 検証のうえ mirror へ配置する (`%LOCALAPPDATA%\dotfiles\tofu\provider-build.json` 一致時は再取得しない)。そのため Go 未導入の `minimum` PC でもそのまま動作する。Pre-release が 404 (初回公開前・未公開ブランチ・30 日超かつ最新 20 本外の GC 後) や取得不能のとき、および未 commit 変更時や `DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1` 指定時はローカルの `CGO_ENABLED=0 go build` へフォールバックする (`DOTFILES_TOFU_PROVIDER_BIN` で任意の事前ビルド済み exe を直接指定することもできる。取得できたアセットの SHA-256 が合わないときは差し替えを隠さないよう `go build` へ戻らず停止する)。
  - 共通機能: `origin = "installed" | "adopted"` 所有権保護、`ModifyPlan` 3-way 衝突ガード (`[DOTFILES_CONFLICT_3WAY]` + diff + 解決 3 択)、`sync.Once` 共有 `winget list` キャッシュ。
  - 全 11 リソース: `windotfiles_release_binary` (`strip_prefix`・`symlink_policy` 対応)・`windotfiles_managed_file`・`windotfiles_env_var`・`windotfiles_user_path`・`windotfiles_winget_package` (`version_policy = "exact" | "at_least"`)・`windotfiles_registry_value`・`windotfiles_msi_package`・`windotfiles_scheduled_task`・`windotfiles_skill_deploy`・`windotfiles_json_merge`・`windotfiles_vscode_extensions` (拡張機能の厳格バージョン固定・宣言外拡張の依存順多パス自動削除＋plan/apply 警告・無害撤去)。
- `tofu/modules/base/`: `win/runner/groups.json` を `jsondecode` で読み込み、グループ (`minimum` / `almost` / `all`) と `[tools]` 上書きを扱う共通モジュール。
- `tofu/modules/vscode/`: VS Code 専用モジュール (OpenTofu 専用。`win/runner` や `module "base"` の `pilot_steps` では扱わない)。winget による VS Code 本体導入 (`windotfiles_winget_package.vscode`: `Microsoft.VisualStudioCode`、`scope = ""` の既定 user スコープで UAC なし・自動更新のため版非固定、`manage_package = true` 既定)・`settings.json` (`extensions.allowed` のバージョン配列を単一正本として拡張マップを自動抽出)・任意 `keybindings.json` (`windotfiles_managed_file` の `source` で 3-way 衝突検知・`dotfiles import tofu` 対応)・`windotfiles_vscode_extensions` を 1 モジュール内で「本体導入 → 設定配布 → 拡張同期」の依存順に構成する。
- `tofu/templates/minimum/main.tf.tmpl`: `dotfiles-private` を持たない PC (`minimum`) 向けの薄いホスト別 `main.tf` 雛形。
- `tofu/e2e/`: 純 Go (`CGO_ENABLED=0`) の自動 E2E テストスイート。実 `dotfiles-win.exe`・実 `tofu.exe`・実 `terraform-provider-windotfiles.exe` と一時隔離 `USERPROFILE` / `LOCALAPPDATA` / `tofu-dir` を使い、全 9 ケース (`T1`〜`T9`) および任意の `pilot_steps` サブセット往復試行 (`CUSTOM`) を実行して構造化レポート (`e2e-report.json`・`summary.md`・ケース別ログ) を出力する。

### 使い方

- 既存の `host.toml` のみのホストでは OpenTofu 層 (`opentofu`・`tofu-provider`・`tofu`、order 87〜89) は待機 (`·`) し、既存手順に影響しない。
- ローカルで始めるには `dotfiles tofu init` で `%USERPROFILE%\.config\dotfiles\tofu\main.tf` を生成し、`dotfiles check` / `dotfiles apply` を実行する（`dotfiles-private` 管理ホストでは `win/hosts/<ユーザー>@<PC>/main.tf` を配置）。
- ローカル State・キャッシュ・`.tofurc` はすべて `%LOCALAPPDATA%\dotfiles\tofu\` に置き、git 作業ツリーには書き込まない。
- 3-way 衝突で停止したときは、`dotfiles import tofu [<resource_address>]`（現地変更の逆取り込み。アドレス省略時は取り込み可能な候補を一覧表示）・`dotfiles apply --steps tofu --force`（`.dotfiles-bak-<日時>` 退避後の強制適用/撤去）・`removed { from = <addr>; lifecycle { destroy = false } }` または `dotfiles tofu state rm <address>`（実物残存のまま管理外へ離脱）の 3 択から選ぶ。
- 管理中のリソースと所有権 (`origin = installed | adopted`) の確認には `dotfiles tofu state list`、実物を残したまま管理外へ切り離すには `dotfiles tofu state rm <address>` を使う。
- `main.tf` の `pilot_steps` に移管した手順 ID (例: `["orca-settings", "mise-shims-path", "ntn"]`) は、現行 `win/runner` 側が自動スキップ (`· OpenTofu 層へ移管済み (手順 tofu で管理)`) して二重管理を防ぐ。未対応の ID を指定したときは `check.pilot_steps_known` と `win/runner` の両方がエラーで止め、旧手順の誤スキップを防ぐ。

### 撤去前提ガード (`[段 2: 画面]`)

ホストの `main.tf` からツールを削除して `dotfiles check` / `dotfiles apply` するとき、Windows 画面設定 (`[段 2: 画面]`) の前提条件が残ったまま本体をアンインストールすると OS の既定動作が壊れるケースがある。手順 `tofu` は `tofu plan -out=%LOCALAPPDATA%\dotfiles\tofu\plan.tfplan` に続けて `tofu show -json` で変更計画を解析し、**純粋な削除 (`actions == ["delete"]`)** に対して拡張可能な撤去前提ガード (`DestroyGuard`) を実行する (`plan.tfplan` は終了時に自動掃除)。

- **更新・再導入 (`replace`: `["delete", "create"]` / `["create", "delete"]`) は対象外**: バージョン更新や再導入時は撤去前提ガードを誤発火させない。
- **`link-picker` 既定ブラウザ撤去前提ガード**: 削除予定に `link-picker` (`link_picker` を含むリソース名・アドレス、または `display_name_prefix` / `name` 等に `link-picker` / `Link Picker` を持つリソース) が含まれる場合、Windows レジストリの `HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{http,https}\UserChoice`（および Windows 11 24H2 以降の `UserChoiceLatest\ProgId`）の `ProgId` を検査する。HTTP または HTTPS のいずれかが Link Picker (`LinkPickerURL`) のままなら以下で安全停止する:
  - `dotfiles check` / `dotfiles apply --dry-run`: 締めの表に `⚠` (`[段 2: 画面]`) として「既定のアプリから HTTP/HTTPS を別のブラウザ (Chrome 等) へ戻してから `dotfiles apply` を再実行してください」を表示する。
  - `dotfiles apply` (**`--force` 指定時も含む**): `tofu apply` を実行せずに `⚠` (`[段 2: 画面]`) で停止する（`UserChoice` は OS ハッシュ保護のためバックアップから自動復旧できないため、`--force` でも解除しない）。実物を残したまま OpenTofu 管理外へ切り離す場合は `dotfiles tofu state rm <address>` を使う。
  - `tofu show -json` やレジストリ読み取り自体に失敗した場合もフェイルクローズで `tofu apply` を実行せず停止する。

### state 管理・補助サブコマンド

| コマンド | 動作 |
| --- | --- |
| `dotfiles tofu init [--tofu-dir <dir>] [--force]` | `dotfiles-private` が無い PC (`minimum`) 向けにローカル `main.tf` 雛形を生成する |
| `dotfiles tofu state list [--tofu-dir <dir>]` | ローカル `terraform.tfstate` (`%LOCALAPPDATA%\dotfiles\tofu\terraform.tfstate`) を読み込み、管理中の全リソースアドレスと `origin` (`installed` = 削除時自動撤去 / `adopted` = 削除時実物保護) を一覧表で表示する。state 未作成時は案内を表示する |
| `dotfiles tofu state rm <address>… [--tofu-dir <dir>]` | `.tofurc` (`TF_CLI_CONFIG_FILE`)・`TF_DATA_DIR`・`-state=...` を自動配線して `tofu state rm` を実行し、実物を残したまま OpenTofu の管理外へ安全に切り離す |
| `dotfiles import tofu [<resource_address>] [--into <dir>]` | `windotfiles_managed_file` の現地変更を repo 側の元ファイルへ逆取り込みする。アドレスを省略した場合や state に見つからない場合は、取り込み可能な `windotfiles_managed_file` 候補を一覧表示して案内する |

### `pilot_steps` で移管できる手順

`module "base"` の `pilot_steps` (既定値 `[]` の opt-in) には、`win/runner` の手順 ID と 1:1 対応する以下の 49 手順を指定できる。各手順の有効/無効 (`Gate`) は `win/runner/groups.json` のグループ既定と `tools` 上書きから `win/runner` と同じ条件で決まり、`tools` で off にするか `pilot_steps` から外して `dotfiles apply` を流すと OpenTofu の state に基づいて自動撤去される。

| カテゴリ | `pilot_steps` ID | 有効条件 (`Gate`) | 管理内容・使うリソース・主な module 変数 |
| --- | --- | --- | --- |
| 環境変数 (Tier 1) | `orca-settings` | `windowsOrca` | `windotfiles_env_var`: `ORCA_TELEMETRY_DISABLED=1`・`DO_NOT_TRACK=1` |
| ユーザー PATH (Tier 1) | `mise-shims-path` | いつも | `windotfiles_user_path` (`prepend`): `%LOCALAPPDATA%\mise\shims` (`mise_shims_dir` で上書き可) |
| ユーザー PATH (Tier 1) | `orca-cli-path` | `windowsOrca` | `windotfiles_user_path` (`append`): `%LOCALAPPDATA%\Programs\orca\resources\bin` |
| 状態・設定ファイル (Tier 1) | `pr-assignee` | `windowsClaudeCode`・`windowsAgy`・`windowsCodex`・`privateSkills` のいずれか | `windotfiles_managed_file`: `%USERPROFILE%\.local\state\dotfiles\pr-assignee.json` (`pr_assignee`: `null` / `"@me"` / GitHub ユーザー名) |
| 状態・設定ファイル (Tier 1) | `notion` | `windowsClaudeCode`・`windowsAgy`・`windowsCodex`・`privateSkills` のいずれか | `windotfiles_managed_file`: `%USERPROFILE%\.local\state\dotfiles\notion.json` (`notion_profile`・`notion_routes`・`notion_override`) |
| 状態・設定ファイル (Tier 1) | `claude-tokens` | `windowsClaudeAccounts` かつ `windowsClaudeCode` | `windotfiles_managed_file`: `%USERPROFILE%\.local\state\dotfiles\claude-tokens.json` (`claude_tokens` マップ) |
| 状態・設定ファイル (Tier 1) | `github-tokens` | いつも | `windotfiles_managed_file`: `%USERPROFILE%\.local\state\dotfiles\github-tokens.json` (`github_tokens` マップ) |
| 状態・設定ファイル (Tier 1) | `claude-t3` | `windowsClaudeCode` | `windotfiles_managed_file`: `win/claude-code/t3/` の `settings.json`・`CLAUDE.t3.md` を LF 正規化して `%USERPROFILE%\.claude\t3\` に配置 |
| JSON 部分マージ (Tier 1) | `terminal` | いつも | `windotfiles_json_merge` (`create_if_missing = false`): `win/windows-terminal/managed.json` を Store 版 Windows Terminal の `settings.json` へ部分マージ |
| JSON 部分マージ (Tier 1) | `herdr-app-keys` | `windowsHerdr` | `windotfiles_json_merge` (`create_if_missing = false`): `win/herdr-app/keys.json` を `<herdr_app_home>\keys.json` へ部分マージ (`herdr_app_home` で上書き可) |
| JSON 部分マージ + 環境変数 (Tier 1) | `t3-code-settings` | `windowsT3Code` | `windotfiles_env_var` (`T3CODE_TELEMETRY_ENABLED=false`) + `windotfiles_json_merge`: `nix/files/t3-code/managed-settings.json` と `launchArgs` (`windowsClaudeCode` 有効時)・`t3_clear_claude_entrypoint` を `~/.t3/userdata/settings.json` へ部分マージ |
| JSON 部分マージ (Tier 1) | `agy-keybindings` | `windowsAgy` | `windotfiles_json_merge` (`create_if_missing = true`): `%USERPROFILE%\.gemini\antigravity-cli\keybindings.json` に `prompt.submit_alternate = ["ctrl+enter", "alt+m"]` を部分マージ |
| JSON 部分マージ (Tier 1) | `claude-env`・`claude-model-settings`・`claude-footer-links`・`claude-statusline` | `windowsClaudeCode` | 単一 `windotfiles_json_merge.claude_settings[0]` (`moved` で旧 `claude_env[0]` から無停止移行): `~/.claude/settings.json` へ有効手順のトップレベルキー (`env`・`modelSettings`・`footerLinksRegexes`・`statusLine`) を合成して部分マージ (`pr_assignee`・`cc_pages_port`) |
| HKCU レジストリ (Tier 1) | `alt-tab` | いつも | `windotfiles_registry_value`: `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\MultiTaskingAltTabFilter = 3` (`REG_DWORD`) |
| HKCU レジストリ (Tier 1) | `privacy-user` | `windowsPrivacy` | `windotfiles_registry_value`: HKCU のプライバシー 4 値 (手書き/タイピング・カスタマイズ・広告 ID・オンライン音声認識) を `REG_DWORD = 0` に揃える |
| HKCU レジストリ (Tier 1) | `international` | いつも | `windotfiles_registry_value`: `win/international/managed.json` (`sShortDate`・`sTimeFormat`・`sShortTime`) を `HKCU\Control Panel\International` へ `REG_SZ` で設定 |
| Release バイナリ + PATH + 設定 (Tier 1) | `cua-driver` | `windowsCuaDriver` | `windotfiles_release_binary` + `windotfiles_user_path` + `windotfiles_managed_file`: `win/pins.json` (`tools.cua-driver`) の固定版・SHA-256 を `jsondecode` で参照して展開し、`%USERPROFILE%\.config\cua-driver\dotfiles-gui.yaml` を生成 (`cua_driver_version` / `cua_driver_sha256` / `cua_driver_url` で上書き可) |
| Release バイナリ + PATH + 設定 + タスク (Tier 1/2) | `cc-pages` | `windowsCcPages` | `windotfiles_release_binary` (`shared_dir = true` で `%LOCALAPPDATA%\dotfiles\bin` に安全共存) + `windotfiles_user_path` (`append`) + `windotfiles_managed_file` (`cc_pages_port` 非 null 時) + `windotfiles_scheduled_task` (`\cc-pages-serve-<USER_SID>`, `conhost.exe --headless ... serve`, `logon_and_interval` 1 分監視・常駐設定): `win/pins.json` (`tools.cc-pages`) を `jsondecode` で参照 (`cc_pages_arch`・`cc_pages_port` 等で上書き可) |
| スケジュールタスク (Tier 2) | `hc-core-at-logon` | いつも (`hc_core_at_logon = true` 時のみ作成) | `windotfiles_scheduled_task`: `\hc-core-at-logon-<USER_SID>` (`conhost.exe --headless "<herdr-core.exe>" server start`, `working_dir = user_profile`, `trigger_type = "logon"`, `priority = 4`, `hidden = true`, `hc_core_at_logon_task_name` で上書き可) |
| Release zip + PATH (Tier 2) | `mupdf` | `windowsMupdf` | `windotfiles_release_binary` (`strip_prefix = "mupdf-<版>-windows"`, `symlink_policy = "reject"`) + `windotfiles_user_path` (`append`): `win/pins.json` (`tools.mupdf`) を参照して `%LOCALAPPDATA%\Programs\mupdf` へ展開 (`mupdf_version` / `mupdf_sha256` / `mupdf_url` で上書き可) |
| Release zip + PATH (Tier 2) | `gcloud` | `windowsGcloud` | `windotfiles_release_binary` (`strip_prefix = "google-cloud-sdk"`, `symlink_policy = "skip"`) + `windotfiles_user_path` (`append`, `\bin`): `win/pins.json` (`tools.gcloud`) を参照して `%LOCALAPPDATA%\Programs\google-cloud-sdk` へ展開 (`gcloud_version` / `gcloud_sha256` / `gcloud_url` で上書き可) |
| 版固定 user-scope winget CLI (Tier 2) | `ntn`・`ghq`・`fzf`・`starship`・`mise`・`glab`・`aws-cli` | `ghq`・`fzf`・`starship`・`mise` はいつも、ほかは `windowsNtn`・`windowsGlab`・`windowsAwsCli` | `windotfiles_winget_package` (`scope = "user"`, `source = "winget"`, `version_policy = "exact"`): `win/pins.json` を `jsondecode` で読んで版・`package_id` を同期 (`Notion.ntn`・`x-motemen.ghq`・`junegunn.fzf`・`Starship.Starship`・`jdx.mise`・`GLab.GLab`・`Amazon.AWSCLI`) |
| 自己更新許容 winget アプリ (Tier 2) | `agy`・`t3-code`・`thorium`・`orca` | `windowsAgy`・`windowsT3Code`・`windowsThorium`・`windowsOrca` | `windotfiles_winget_package` (`version_policy = "at_least"`, `agy` は `version_command = ["agy", "--version"]` で実バイナリ版を参照, `orca` のみ `scope = ""`): `win/pins.json` の固定版以上を保証し、自己更新された新しい版は下げない (`Google.AntigravityCLI`・`T3Tools.T3Code`・`EDRLab.Thorium`・`StablyAI.Orca`) |
| 版非固定 user-scope winget アプリ (Tier 2) | `notion-app`・`discord`・`slack`・`gemini-desktop`・`treesize`・`line`・`op-cli` | `windowsNotionApp`・`windowsDiscord`・`windowsSlack`・`windowsGeminiDesktop`・`windowsTreeSize`・`windowsLine`・`onePassword` | `windotfiles_winget_package` (`version = null`): 未導入時のみ導入し、不要時は撤去 (`Notion.Notion`・`Discord.Discord`・`SlackTechnologies.Slack`・`Google.GeminiDesktop`・`JAMSoftware.TreeSize.Free`・Microsoft Store `msstore` の `XPFCC4CD725961`・`AgileBits.1Password.CLI`) |
| per-user MSI パッケージ (Tier 2) | `ask-reason`・`link-picker`・`pjpd` | `windowsAskReason`・`windowsLinkPicker`・`windowsPjpd` | `windotfiles_msi_package`: `win/pins.json` の MSI 版・SHA-256 (`link-picker` は `product_code` も) を参照してサイレント導入・撤去 (`link_picker_desktop_shortcut`・`link_picker_user_path`・`pjpd_json_dispatcher`)。`link-picker` 削除時は `LinkPickerDefaultBrowserGuard` と連携 |
| ツール付属スキル配布 (Tier 2) | `op-reason-skill`・`agy-op-reason-skill`・`codex-op-reason-skill` | `onePassword` かつ各エージェント (`windowsClaudeCode`・`windowsAgy`・`windowsCodex`) | `windotfiles_managed_file` (`source`): `%LOCALAPPDATA%\Programs\op-reason\SKILL.md` を各エージェントの `skills\op-reason\SKILL.md` へ配置 |
| ディレクトリ配布 (Tier 2) | `herdr-app-mods` | `windowsHerdr` | `windotfiles_skill_deploy`: `win/herdr-app/mods/` の各 mod (`pjp-spaces` 除く) を `<herdr_app_home>\mods\` へマニフェスト追跡配布 (`gpui-kit.d.ts`・`jsconfig.json`・`.*` 除外) |

`main.tf` での有効化例 (`module "base"` の `source` は Windows 絶対パス `C:/...` ではなく、同一ドライブ上なら相対パス、別ドライブ時は `file:///...` を使う):

```hcl
module "base" {
  source         = "../../../ghq/github.com/pollenjp/dotfiles/win/tofu/modules/base"
  repo_root      = "C:/Users/example/ghq/github.com/pollenjp/dotfiles"
  group          = "almost"
  user_profile   = "C:\\Users\\example"
  local_app_data = "C:\\Users\\example\\AppData\\Local"

  pilot_steps = [
    "orca-settings",
    "mise-shims-path",
    "orca-cli-path",
    "pr-assignee",
    "github-tokens",
    "claude-t3",
    "ntn",
    "ghq",
    "fzf",
    "starship",
    "mise",
    "discord",
  ]

  pr_assignee = "alice"
  tools = {
    windowsOrca = true
  }
}
```

### OpenTofu 管理ファイルの取り込みを PR にする手順

```powershell
$clone = "$HOME\ghq\github.com\pollenjp\dotfiles"
$wt = "$HOME\.herdr\worktrees\dotfiles\tofu-import"
git -C $clone fetch origin
git -C $clone worktree add $wt -b chore/tofu-import origin/main
dotfiles import tofu windotfiles_managed_file.demo --into $wt
git -C $wt diff -- win/tofu
git -C $wt add -A -- win/tofu
git -C $wt commit -m 'chore: OpenTofu 管理ファイルの現地変更を取り込む'
git -C $wt push -u origin HEAD
Push-Location $wt; gh pr create --fill; Pop-Location
git -C $clone worktree remove $wt
```

### 自動 E2E テストスイート (`win/tofu/e2e/`・`win-tofu-e2e.yml`)

`win/tofu/e2e/` は、Windows OpenTofu 層の実機挙動（実 `msiexec`・実 Windows Task Scheduler・実 HKCU レジストリ・実ファイル/PATH/env）を独立・冪等に検証する純 Go (`CGO_ENABLED=0`) の自動 E2E テストスイート。PR・`main` push 時および手動 (`workflow_dispatch`)・再利用可能 (`workflow_call`) 呼び出し時に [`.github/workflows/win-tofu-e2e.yml`](../.github/workflows/win-tofu-e2e.yml) が GitHub-hosted `windows-latest` runner 上で自動実行する。

#### テストケース一覧 (`T1`〜`T9` + `CUSTOM`)

| ケース | 検証内容 |
| --- | --- |
| `T1` | 基盤導入・冪等性 (`dotfiles tofu init` の相対パス `source` 生成 → `dotfiles apply --steps opentofu,tofu-provider,tofu` → 2 回目 `check` 差分ゼロ) |
| `T2` | Tier 1 軽量設定 (`orca-settings`・`mise-shims-path`・`orca-cli-path`・`pr-assignee`・`notion`・`claude-tokens`・`github-tokens`・`claude-t3`・`alt-tab`・`privacy-user`・`international`・`herdr-app-mods`・`op-reason-skill`) の `origin=installed` 導入 → 差分ゼロ → 自動撤去 & 元値復元 |
| `T3` | `json_merge` (`terminal`・`herdr-app-keys`・`t3-code-settings`・`agy-keybindings`・統合 `claude_settings` [`claude-env`・`claude-model-settings`・`claude-footer-links`・`claude-statusline`]) の管理外キー保持 → 現地編集による `[DOTFILES_CONFLICT_3WAY]` (`Kind::Manual`) 停止 → `--force` による `.dotfiles-bak-*` 退避上書き → `removed { lifecycle { destroy = false } }` の実物保持離脱 → 削除時の管理キー元値復元 |
| `T4` | Release バイナリ + Scheduled Task (`cua-driver` の展開・Manifest・PATH 往復、`cc-pages` の `dotfiles\bin` 共存・`\cc-pages-serve-<SID>` 登録、`hc-core-at-logon` の `\hc-core-at-logon-<SID>` 登録、`mupdf`・`gcloud` のローカル zip `strip_prefix` / `symlink_policy=skip` 展開・PATH 往復、PS5.1 非ハング冪等性・撤去) |
| `T5` | per-user MSI 3 種 (`ask-reason`・`link-picker`・`pjpd`) の実 `msiexec` 導入 → 2 回目 `check` 差分ゼロ (HKCU/HKLM/UserData 走査の回帰検証) → 実 `msiexec /x` アンインストール |
| `T6` | `winget_package` 往復 (`-winget-mode stub` 既定: 純 Go スタブ `winget.exe` / `agy.exe` で `exact`・`at_least` + `version_command`・未固定 [`treesize`・`op-cli`]・`adopted` 保護を検証。`-winget-mode real` で実機 `winget`、`-winget-mode skip` でスキップ) |
| `T7` | `origin=adopted` 保護 (事前配置したファイル・PATH・レジストリ・スタブ winget が撤去時に保護されること) および `dotfiles tofu state list` / `dotfiles tofu state rm` |
| `T8` | `[段 2: 画面]` 撤去前提ガード (`LinkPickerDefaultBrowserGuard` が `LinkPickerURL` 検知時および読み取り失敗時に `check`・`apply --force` ともフェイルクローズ停止し、解除後に撤去を許可すること) |
| `T9` | 二重管理防止スキップ (`pilot_steps` 指定手順が `win/runner` の直列・並列両経路で `Kind::Info` 自動スキップされること) と Provider バイナリ差し替え (SHA-256 変更)・ロック不一致時の `.terraform.lock.hcl` 自動追従・復旧 |
| `CUSTOM` | `-pilot-steps` (`supported_pilot_steps` の任意サブセット) を「導入 (`apply`) → 冪等 (`check` 差分ゼロ) → 撤去 (`pilot_steps = []`)」で 1 往復試行 |

#### 手元からの実行・`gh workflow run` による試行例

```powershell
# ローカル Windows 実機 / VM でビルドして直接実行する例
$env:CGO_ENABLED = '0'
go -C win/tofu/provider build -o "$env:TEMP\terraform-provider-windotfiles.exe" .
go -C win/tofu/e2e build -o "$env:TEMP\win-tofu-e2e.exe" .
cargo build --manifest-path win/runner/Cargo.toml --locked

# 全 9 ケースをスタブ winget で実行
& "$env:TEMP\win-tofu-e2e.exe" `
  -repo $PWD.Path `
  -runner-bin "$PWD\win\runner\target\debug\dotfiles-win.exe" `
  -provider-bin "$env:TEMP\terraform-provider-windotfiles.exe" `
  -out-dir "$env:TEMP\win-tofu-e2e-out" `
  -winget-mode stub

# 実機 winget (-winget-mode real) で T6 (standard / full) を検証
& "$env:TEMP\win-tofu-e2e.exe" `
  -repo $PWD.Path `
  -runner-bin "$PWD\win\runner\target\debug\dotfiles-win.exe" `
  -provider-bin "$env:TEMP\terraform-provider-windotfiles.exe" `
  -cases T6 -winget-mode real -suite standard
```

GitHub Actions (`windows-latest`) 上で手元から柔軟に試行する例:

```sh
# 任意の pilot_steps サブセットだけを CUSTOM ケースで往復試行 (cases 省略時は自動で CUSTOM のみ実行)
gh workflow run win-tofu-e2e.yml -f pilot_steps="cc-pages,ask-reason,terminal"

# ケースと PowerShell ホスト (Windows PowerShell 5.1) を指定して実行
gh workflow run win-tofu-e2e.yml -f cases="T1,T4,T5,T8" -f shell="powershell"

# 特定ブランチ (ref) で全 9 ケース + CUSTOM を実行し、レポートとログを artifact 保存
gh workflow run win-tofu-e2e.yml -f ref="feat/win-tofu-e2e" -f cases="all" -f pilot_steps="cua-driver" -f upload_logs=true
```

他 workflow から `workflow_call` で呼び出す例:

```yaml
jobs:
  verify-win-tofu:
    uses: pollenjp/dotfiles/.github/workflows/win-tofu-e2e.yml@main
    with:
      cases: "T1,T2,T3,T4,T5"
      winget_mode: "stub"
      shell: "pwsh"
      upload_logs: true
```

#### 単体テスト・静的解析 (Linux / Windows 共通)

`win/tofu/e2e/` は `./nix/scripts/check-go.sh` および CI (`.github/workflows/go.yml`) の自動対象に含まれており、Linux 上で入力バリデーション・`locals.tf` / `pins.json` / `groups.json` 照合・HCL 生成・スタブ動作・レポート集計の単体テストおよび `GOOS=windows GOARCH=amd64 CGO_ENABLED=0` クロスビルドが検証される。
