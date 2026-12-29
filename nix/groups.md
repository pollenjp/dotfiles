<!-- 生成物 (dotfiles の nix/lib/host-summary/)。手で直さない -->

> 生成物。手で直さない。出し直すのは dotfiles の root で `nix eval --raw ./nix#lib.groupsDoc > nix/groups.md`。古ければ CI (flake の checks の groups-doc) が落ちる。

# 設定グループ

ホストは設定グループを 1 つ選ぶ (`mkHome` の `group`)。グループは道具の集合で、グループに入る道具の switch は全部既定で on、入らない道具は既定で off になる (dotfiles-private の ADR 109)。選び方・直し方・setup の振る舞いは [README の「設定グループ」](./README.md#設定グループ)。ここは `nix/lib/groups.nix` の表と、作り物のホストの値から作った生成物。登録したホストごとの図 (グループの入れ子の領域と、ホストごとの囲みの線) は dotfiles-private の `docs/hosts/` にある (dotfiles-private の ADR 093)。

## グループ

| グループ | 使う PC と何を入れるか | 入る道具の switch |
| --- | --- | --- |
| `minimum` | どの PC にも初めからあってほしいもの (基本の道具と、証明書の束・掃除)。ほとんどのホストはこれにして、使う道具をホストのファイルで足す (グループを書かないホストもこれ) | 2 / 22 |
| `almost` | all から all だけの Windows 道具 (windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode) を除いたもの (Linux の道具は all と同じ、Windows はこれらだけ既定で off)。これらを入れずに他の全部を揃えたい PC で選ぶ | 22 / 22 |
| `all` | 道具を全部入れる (minimum・almost の全部と、windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode を含むほかの道具の switch の全部)。環境が合わない道具 (WSL だけ・Linux だけなど) は、そのマシンでは入らない。道具の前提 (1Password の署名の鍵・Windows の側の SSH の中継・Notion の宛先など) もそろう PC で選ぶ (README の「設定グループ」) | 22 / 22 |

`minimum` ⊂ `almost` ⊂ `all`。グループを書かないホストは `minimum`。

## 基本の道具 (switch なし)

どのグループにも入り、いつも入る (`minimum` の中)。外したいホストが出たら、そのとき switch を足す。

- shell (fish・bash)
- starship (prompt)
- git
- ssh
- vim と neovim
- tmux
- CLI (rg・fd・jq・fzf・gh・ghq など)
- mise
- direnv
- python

## 道具の switch と、グループに入るか

on の道具は、そのグループのホストで既定で on になる。ただし効く条件 (そのマシンの環境と、頼るほかの道具) が合わなければ、グループに入っていても既定で off になる (要約の表と図では「–」)。グループに入らない道具も、ホストのファイルで on にできる。

| 道具 | option (`dotfiles.…`) | `minimum` | `almost` | `all` | 効く条件 |
| --- | --- | --- | --- | --- | --- |
| .exe の起動の記録 (WSL) | `wsl.exeExecTrace.enable` | off | on | on | `wsl.enable` |
| eth0 の MTU の見張り (WSL) | `wsl.mtuGuard.enable` | off | on | on | `wsl.enable` |
| 証明書の束を OS の信頼ストアに寄せる | `osCaBundle.enable` | on | on | on |  |
| 使わない store path・mise の版の掃除 | `cleanup.enable` | on | on | on |  |
| Claude Code 一式 | `claude.enable` | off | on | on |  |
| herdr-core (hc) | `herdrCore.enable` | off | on | on | Linux (macOS でない) |
| systemd の linger (ログアウトしても user の service を止めない) | `linger.enable` | off | on | on | 既定は `herdrCore.enable` に従う・Linux (macOS でない) |
| herdr-app (desktop app) | `herdrApp.enable` | off | on | on | Linux (macOS でない)・`herdrCore.enable` |
| cursor-agent | `cursorAgent.enable` | off | on | on |  |
| T3 Code (t3 と t3code.service) | `t3Code.enable` | off | on | on | Linux (macOS でない)・`claude.enable` |
| private な skill (agent-skills-private の clone) | `privateSkills.enable` | off | on | on |  |
| cc-pages | `ccPages.enable` | off | on | on |  |
| 集約ハブ ~/h | `herdr.hub.enable` | off | on | on |  |
| Notion Dev Tracker | `devTracker.enable` | off | on | on |  |
| 1Password | `onePassword.enable` | off | on | on | WSL なら `wsl.onePassword.windowsUserName` (既定は `wsl.windowsUserName`) が null でない (WSL でなければいつも) |
| op-reason の SSH の中継 | `opReason.sshRelay.enable` | off | on | on | `wsl.enable`・`onePassword.enable` |
| ask-reason (理由の窓) と、エージェントへの hook | `askReason.enable` | off | on | on | `wsl.enable` |
| ntn (Notion の CLI) | `ntn.enable` | off | on | on |  |
| glab (GitLab の CLI) | `glab.enable` | off | on | on |  |
| Codex CLI (OpenAI) | `codex.enable` | off | on | on |  |
| Antigravity (agy) 一式 | `agy.enable` | off | on | on |  |
| git の名前とメール (pollenjp・pollenjp-sub) | `git.identity.enable` | off | on | on |  |

## Windows の runner だけが読む道具

Nix の option を持たず、Windows の runner のホストの値 (dotfiles-private の `win/hosts/*.toml`) の `[tools]` で選ぶ。グループごとの既定は、同じ表から書き出す `win/runner/groups.json` (書き方は [win/README.md の「ホストの値」](../win/README.md#ホストの値))。表の道具のうち runner も読むもの (`privateSkills`・`herdrHub` など) は、上の表と同じ名前で `[tools]` に書く。

| 道具 | `[tools]` | `minimum` | `almost` | `all` | 効く条件 |
| --- | --- | --- | --- | --- | --- |
| Windows の Claude Code | `windowsClaudeCode` | off | on | on |  |
| Windows の herdr-app・herdr-core | `windowsHerdr` | off | on | on |  |
| Windows の T3 Code | `windowsT3Code` | off | on | on |  |
| Windows の claude-personal・claude-work | `windowsClaudeAccounts` | off | on | on | `windowsClaudeCode` |
| Windows の Claude Desktop (MSIX) | `windowsClaudeDesktop` | off | off | on |  |
| Windows の ntn | `windowsNtn` | off | on | on |  |
| Windows の GitLab CLI (glab) | `windowsGlab` | off | on | on |  |
| Windows の AWS CLI (aws) | `windowsAwsCli` | off | on | on |  |
| Windows の Google Cloud CLI (gcloud) | `windowsGcloud` | off | on | on |  |
| Windows の MuPDF (mutool) | `windowsMupdf` | off | on | on |  |
| Windows の Codex CLI | `windowsCodex` | off | on | on |  |
| Windows の Antigravity (agy) | `windowsAgy` | off | on | on | `windowsChrome` |
| Windows の OpenSSH (固定した版) | `windowsOpenssh` | off | on | on |  |
| Windows の Tailscale | `windowsTailscale` | off | on | on |  |
| Windows の sshd (Tailscale から鍵で入る) | `windowsSshd` | off | on | on |  |
| Windows の type-clipboard | `windowsTypeClipboard` | off | on | on |  |
| Windows の ask-reason (理由の窓) と、Windows のエージェントへの hook | `windowsAskReason` | off | on | on |  |
| Windows の link-picker (リンクを開くブラウザと profile を選ぶ窓) | `windowsLinkPicker` | off | on | on |  |
| Windows の cc-pages (exe とログオンの task の serve) | `windowsCcPages` | off | on | on |  |
| Windows の Thorium Reader | `windowsThorium` | off | on | on |  |
| Windows の Orca | `windowsOrca` | off | on | on |  |
| Windows の Google Chrome | `windowsChrome` | off | on | on |  |
| Windows の 1Password (デスクトップアプリ) | `windowsOnePassword` | off | on | on |  |
| Windows の Everything | `windowsEverything` | off | on | on |  |
| Windows の 7-Zip | `windowsSevenZip` | off | on | on |  |
| Windows の Notion (デスクトップ版) | `windowsNotionApp` | off | on | on |  |
| Windows の Discord | `windowsDiscord` | off | on | on |  |
| Windows の OBS Studio | `windowsObsStudio` | off | on | on |  |
| Windows の Slack | `windowsSlack` | off | on | on |  |
| Windows の Firefox | `windowsFirefox` | off | on | on |  |
| Windows の Google Drive | `windowsGoogleDrive` | off | on | on |  |
| Windows の Gemini (デスクトップ版) | `windowsGeminiDesktop` | off | on | on |  |
| Windows の ScreenToGif | `windowsScreenToGif` | off | on | on |  |
| Windows の Voicemeeter Banana | `windowsVoicemeeter` | off | on | on |  |
| Windows の Rufus | `windowsRufus` | off | on | on |  |
| Windows の TreeSize Free | `windowsTreeSize` | off | on | on |  |
| Windows の LINE | `windowsLine` | off | on | on |  |
| Windows の Visual Studio Code | `windowsVsCode` | off | off | on |  |
| Windows の電源とスクリーンセーバー (ホストの値の [power]) | `windowsPower` | off | on | on |  |
| Windows の日本語の入力方式を Google 日本語入力だけにする | `windowsGoogleImeOnly` | off | on | on |  |
| Windows の既定の文字コードを UTF-8 にする (UAC・再起動) | `windowsUtf8Locale` | off | on | on |  |
| Windows の OneDrive を外す (リンクしていなければ) | `windowsOneDriveRemoval` | off | off | on |  |
| Windows に WSL と distro (ホストの値の [wsl]) を入れる (UAC・再起動) | `windowsWsl` | off | on | on |  |
| Windows のプライバシーの設定を共有しない側に揃える (PC 全体のものは UAC) | `windowsPrivacy` | off | on | on |  |
| Windows の Cua Driver MCP (画面設定の自動操作) | `windowsCuaDriver` | off | off | on |  |
| Windows の pJPD (構成図エディタ) | `windowsPjpd` | off | on | on |  |
| pollenjp の private な repo (dotfiles-private・agent-skills-private) (Windows) | `pjpPrivateRepos` | off | on | on | `windowsGh` |
| Windows の GitHub CLI (gh) の導入とログイン | `windowsGh` | off | on | on |  |

## 作り物のホストの値

`nix/lib/group-examples.nix` のホスト (値は作り物)。**太字**はホストで決めた値。「–」は効かない (値は on か、グループに入るが、環境の条件か効く条件が合わない)。

- `minimum`: minimum (グループの既定のまま。WSL)
- `minimum-claude`: minimum に Claude Code だけを足したホスト (`claude.enable = true`。WSL)
- `almost-wsl`: almost (WSL。Linux の道具は all と同じ)
- `all-wsl`: all (WSL)
- `all-linux`: all (WSL でない Linux)

| 道具 | `minimum` | `minimum-claude` | `almost-wsl` | `all-wsl` | `all-linux` |
| --- | --- | --- | --- | --- | --- |
| グループ | **`minimum`** | **`minimum`** | **`almost`** | **`all`** | **`all`** |
| 環境 | WSL | WSL | WSL | WSL | Linux (WSL でない) |
| .exe の起動の記録 (WSL) | off | off | on | on | – |
| eth0 の MTU の見張り (WSL) | off | off | on | on | – |
| 証明書の束を OS の信頼ストアに寄せる | on | on | on | on | on |
| 使わない store path・mise の版の掃除 | on | on | on | on | on |
| Claude Code 一式 | off | **on** | on | on | on |
| herdr-core (hc) | off | off | on | on | on |
| systemd の linger (ログアウトしても user の service を止めない) | off | off | on | on | on |
| herdr-app (desktop app) | off | off | on | on | on |
| cursor-agent | off | off | on | on | on |
| T3 Code (t3 と t3code.service) | off | off | on | on | on |
| private な skill (agent-skills-private の clone) | off | off | on | on | on |
| cc-pages | off | off | on | on | on |
| 集約ハブ ~/h | off | off | on | on | on |
| Notion Dev Tracker | off | off | on | on | on |
| 1Password | off | off | on | on | on |
| op-reason の SSH の中継 | off | off | on | on | – |
| ask-reason (理由の窓) と、エージェントへの hook | off | off | on | on | – |
| ntn (Notion の CLI) | off | off | on | on | on |
| glab (GitLab の CLI) | off | off | on | on | on |
| Codex CLI (OpenAI) | off | off | on | on | on |
| Antigravity (agy) 一式 | off | off | on | on | on |
| git の名前とメール (pollenjp・pollenjp-sub) | off | off | on | on | on |
