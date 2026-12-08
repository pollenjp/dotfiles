# このリポジトリ独自のオプション定義。
#
# 有効な組み合わせが構造に出るよう、WSL 固有の設定は dotfiles.wsl 配下へ入れ子にしている。
#
#   dotfiles.group                               設定グループ (minimum・all。既定 minimum)。グループに入る道具の switch が既定で on になる
#   dotfiles.onePassword.enable                  1Password を使うか (WSL ならホスト側 Windows の、それ以外はこのマシンの。既定は all だけ on)
#   dotfiles.opReason.sshRelay.enable            op-reason の SSH の中継を WSL の側で使うか (WSL の ssh を op-reason-ssh に向ける。Windows の側は runner のホストの値。既定は all だけ on)
#   dotfiles.opReason.sshRelay.mode              その中継のモード (per-call・show-only。既定 per-call)
#   dotfiles.git.identity.enable                 git の名前とメールを個人のアカウント (pollenjp・pollenjp-sub) にするか (既定は all だけ on)
#   dotfiles.wsl.enable                          WSL か
#   dotfiles.wsl.windowsUserName                 ホスト側 Windows のユーザー名 (/mnt/c/Users/<名前>)
#   dotfiles.wsl.windowsFiles.enable             repo 直下の win/ を Windows 側へ配るか
#   dotfiles.wsl.windowsFiles.typeClipboard.enable  Windows に自作の type-clipboard を固定した版で入れるか (既定は all だけ on。win/ を配るマシン)
#   dotfiles.wsl.windowsFiles.ntn.enable         Windows に ntn (Notion の CLI) を winget で固定した版で入れるか (既定は all だけ on。win/ を配るマシン)
#   dotfiles.wsl.windowsFiles.codex.enable       Windows に Codex CLI を winget で固定した版で入れるか (runner だけ。既定は all だけ on。UAC の確認は出ない)
#   dotfiles.wsl.windowsFiles.agy.enable         Windows に Antigravity (agy) を winget で固定した版で入れ、~/.gemini/ の設定一式を置くか (runner だけ。既定は all だけ on。UAC の確認は出ない)
#   dotfiles.wsl.windowsFiles.everything.enable  Windows に Everything を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない。UAC の確認が出る)
#   dotfiles.wsl.windowsFiles.sevenZip.enable    Windows に 7-Zip を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない。UAC の確認が出る)
#   dotfiles.wsl.windowsFiles.notionApp.enable   Windows に Notion のデスクトップ版を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない)
#   dotfiles.wsl.windowsFiles.discord.enable     Windows に Discord を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない)
#   dotfiles.wsl.windowsFiles.obsStudio.enable   Windows に OBS Studio を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない。UAC の確認が出る)
#   dotfiles.wsl.windowsFiles.slack.enable       Windows に Slack を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない)
#   dotfiles.wsl.windowsFiles.screenToGif.enable Windows に ScreenToGif を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない。UAC の確認が出ることがある)
#   dotfiles.wsl.windowsFiles.voicemeeter.enable Windows に Voicemeeter Banana を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない。UAC の確認と再起動が要る)
#   dotfiles.wsl.windowsFiles.nodejs.enable      Windows に Node.js (LTS) を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない。UAC の確認が出る)
#   dotfiles.wsl.windowsFiles.power.enable       Windows の電源 (電源につないだときの画面を消す・スリープ・休止状態) とスクリーンセーバーを runner のホストの値の [power] に揃えるか (runner だけ。既定は all だけ on)
#   dotfiles.wsl.windowsFiles.googleImeOnly.enable  Windows の日本語の入力方式を Google 日本語入力だけにする (Microsoft IME を外す) か (runner だけ。既定は all だけ on)
#   dotfiles.wsl.windowsFiles.utf8Locale.enable  Windows の既定の文字コード (ACP・OEMCP・MACCP) を UTF-8 にするか (runner だけ。既定は all だけ on。UAC の確認が出て、効くのは再起動の後)
#   dotfiles.wsl.windowsFiles.oneDriveRemoval.enable  Windows の OneDrive を外すか (runner だけ。既定は all だけ on。リンクしていれば外さずに知らせる)
#   dotfiles.wsl.windowsFiles.wsl.enable         Windows に WSL と distro (runner のホストの値の [wsl]。既定は Ubuntu-24.04 を u24 で) を入れるか (runner だけ。既定は all だけ on。UAC の確認と再起動が要る)
#   dotfiles.wsl.windowsFiles.privacy.enable     Windows のプライバシーの設定 (位置情報・診断データ・広告 ID など) を共有しない側に揃えるか (runner だけ。既定は all だけ on。PC 全体のものは UAC の確認が出る)
#   dotfiles.wsl.windowsFiles.claudeCode.enable  Windows に Claude Code を winget で固定した版で入れるか (既定は all だけ on。win/ を配るマシン)
#   dotfiles.wsl.windowsFiles.claudeAccounts.enable  Windows の runner が claude-personal・claude-work を用意するか (既定は all だけ on。UAC の確認が出る)
#   dotfiles.wsl.windowsFiles.claudeDesktop.enable  Windows に Claude Desktop を winget の MSIX で入れるか (runner だけ。既定は all だけ on。UAC の確認が出る)
#   dotfiles.wsl.windowsFiles.herdr.enable       Windows に herdr と herdr-app を固定した版で入れるか (既定は all だけ on。win/ を配るマシン)
#   dotfiles.wsl.windowsFiles.openssh.enable     Windows の OpenSSH を winget で固定した版に入れ替えるか (既定は all だけ on。win/ を配るマシン)
#   dotfiles.wsl.windowsFiles.tailscale.enable   Windows に Tailscale を winget で固定した版で入れるか (既定は all だけ on。win/ を配るマシン)
#   dotfiles.wsl.windowsFiles.sshd.enable        Windows に sshd (OpenSSH Server) を入れ、Tailscale から鍵でだけ入れるようにするか (既定は all だけ on。win/ を配るマシン)
#   dotfiles.wsl.windowsFiles.sshd.authorizedKeys  その sshd に入れる公開鍵 (authorized_keys の行。既定 null: dotfiles は鍵を置かない)
#   dotfiles.wsl.windowsFiles.t3Code.enable      Windows に T3 Code を winget で固定した版で入れ、設定を合わせるか (runner だけ。既定は all だけ on)
#   dotfiles.wsl.windowsFiles.thorium.enable     Windows に Thorium Reader を winget で固定した版で入れるか (runner だけ。既定は all だけ on。UAC の確認は出ない)
#   dotfiles.wsl.windowsFiles.chrome.enable      Windows に Google Chrome を winget で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない。入れるときだけ UAC の確認が出る)
#   dotfiles.wsl.windowsFiles.onePassword.enable Windows に 1Password のデスクトップアプリを winget の MSIX で、入っていなければ入れるか (runner だけ。既定は all だけ on。版は固定しない。UAC の確認は出ない)
#   dotfiles.wsl.onePassword.windowsUserName     WSL で 1Password のパスに要る Windows ユーザー名 (既定は上の windowsUserName)
#   dotfiles.wsl.exeExecTrace.enable             WSL から起動された .exe を祖先付きで常時記録するか (ADR 012。既定は all だけ on。WSL)
#   dotfiles.wsl.mtuGuard.enable                 WSL の eth0 の MTU を上限まで下げ続ける見張り (system の unit) を置くか (既定は all だけ on。WSL)
#   dotfiles.wsl.mtuGuard.maxMtu                 その上限 (既定 1350。1280〜1500)
#   dotfiles.claude.enable                       Claude Code 一式 (設定・hook・skill・status line・plugin・mise の claude) を入れるか (既定は all だけ on)
#   dotfiles.claude.tokens                       このホストのどのアカウント (default は素の claude。personal・work は宣言で token にする) に、どの claude setup-token の token を置いたか (呼び名・1Password の参照。値は持たない)
#   dotfiles.privateSkills.enable                private な skill 置き場 (agent-skills-private) を clone して繋ぐか (既定は all だけ on)
#   dotfiles.devTracker.enable                   Notion Dev Tracker (pjp-dev-tracker) を使うマシンか (既定は all だけ on)
#   dotfiles.devTracker.inbox.enable             やめた (旧 herdr のハブの見回り役の systemd の unit。書いても何もせず、消すよう警告する)
#   dotfiles.notion.profile                      Notion へ書く skill が既定に使う宛先のプロファイル名
#   dotfiles.notion.routes                       作業中の repo から宛先のプロファイルを決める、このマシンだけの規則
#   dotfiles.notion.override                     プロファイルの値をこのマシンだけ差し替える
#   dotfiles.notion.tokens                       このマシンで Notion の API キーを使うプロファイルと、その種類 (integration・personal)・1Password の項目の参照 (値は持たない)
#   dotfiles.agents.gitViaGh.enable              エージェントの git と plugin の取得・fetch 系の abbr / alias・setup の取得・hc の core の env を gh の資格情報 (HTTPS) で GitHub へ通すか
#   dotfiles.agents.videoOffer.autoStart.enable  設計・PR のときに解説動画の短尺を答えを待たずに作り始めるか (既定 false: 先に聞く)
#   dotfiles.agents.heavyJobs.limitPercent       重い処理 (動画の書き出し・推論など) が使ってよい CPU とメモリの、マシン全体に対する割合 (既定 70)
#   dotfiles.agents.sshAgentNotice.extraCommands 中で ssh を打つ道具のうち、打つ前に「1Password の承認が出るかも」と知らせるもの
#   dotfiles.agents.iacGuard.enable              エージェントが打つ terraform・tofu・terragrunt の apply など (実物を変える操作) を hook で止めるか (既定 true)
#   dotfiles.mise.minimumReleaseAge              mise が入れる版の遅延 (既定 9d。setup が ~/.config/mise/config.toml に書く)
#   dotfiles.mise.releaseAgeOverrides            期間を区切って遅延を緩める上書きの list (from・zeroDays・reason。日付は Asia/Tokyo)
#   dotfiles.cursorAgent.enable                  cursor-agent (Cursor の CLI) を mise で入れるか (既定は all だけ on。setup が入れた版に固定する)
#   dotfiles.t3Code.enable                       T3 Code の CLI (t3) と service (t3code.service) を固定した版で入れ、設定を合わせるか (既定は all だけ on。Linux)
#   dotfiles.t3Code.clearClaudeEntrypoint        T3 Code の Claude に CLAUDE_CODE_ENTRYPOINT="" を渡すか (クレジットを使う間だけの手当て。既定 false)
#   dotfiles.cleanup.enable                      使わなくなった Nix の store path・世代と mise の版を週 1 回消すか (minimum の道具。既定 true)
#   dotfiles.ccPages.enable                      cc-pages (clone と build・常駐のビューア) を入れるか (既定は all だけ on)
#   dotfiles.ccPages.port                        cc-pages のビューアが待ち受ける port (null なら cc-pages の既定の 7777)
#   dotfiles.ntn.enable                          ntn (Notion CLI) を入れるか (既定は all だけ on)
#   dotfiles.ntn.keyring                         ntn (Notion CLI) の config.json の keyring (null なら触らない。false で token を auth.json に置く)
#   dotfiles.codex.enable                        Codex CLI (OpenAI のコーディング エージェントの CLI。nixpkgs の codex) を入れるか (既定は all だけ on)
#   dotfiles.agy.enable                          Antigravity (agy) 一式 (設定・skill・rule・hook・status line・mise の agy・agy-git・abbr/alias a) を入れるか (既定は all だけ on)
#   dotfiles.herdr.enable                        やめた (旧 herdr の TUI。書いても何もせず、消すよう警告する)
#   dotfiles.herdr.hub.enable                    集約ハブ (Windows の herdr-app のハブ。表の herdrHub) を使うか。Linux では何もしない (既定は all だけ on)
#   dotfiles.herdrCore.enable                    herdr-core (hc) を入れるか (既定は all だけ on。Linux。herdr-app が SSH でつなぐ machine の側に要る)
#   dotfiles.linger.enable                       systemd の linger を setup が有効にするか (既定は herdrCore.enable と同じ。ログアウトしても user の service を止めない)
#   dotfiles.osCaBundle.enable                   自前の証明書の束を持つツールを、環境変数で OS の信頼ストアに寄せるか (Linux。minimum の道具。既定 true)
#   dotfiles.osCaBundle.requestsCaBundle.enable  そのうち REQUESTS_CA_BUNDLE も入れるか
#
# 道具の switch の既定は、グループ (lib/groups.nix の表) に入るかと、そのマシンの環境 (WSL か・win/ を配るか・Linux か) で決まる。
# 式は表を読まずに素で書く (`config.dotfiles.group == "all" && …`。dotfiles-private の hostmap の読み手がたどれる形)。表と合うかは
# tests/groups.nix (flake の checks の groups-state) が確かめる。どれも option の既定 (優先度 1500) なので、ホストの素の値が勝つ。
#
# 親が false なら子は意味を持たない、という関係がそのまま階層になっている。
# 平坦に並べていたときの「どの組み合わせが有効なのか判らない」を避けるため。
{
  config,
  options,
  lib,
  pkgs,
  ...
}:

let
  # JSON にそのまま書き出せる値 (dotfiles.claude.notion.override 用)
  jsonValue = (pkgs.formats.json { }).type;

  # 暦にある日付 (YYYY-MM-DD。dotfiles.mise.releaseAgeOverrides の from 用)。nixpkgs の猶予の例外の date
  # (lib/release-age.nix) と共用する
  calendarDate = import ../lib/calendar-date.nix { inherit lib; };

  # 設定グループと道具の表 (lib/groups.nix)。ここでは dotfiles.group の値を確かめる (やめたグループに案内を出す) ためにだけ読み、
  # 道具の switch の既定は表を読まずに素の式で書く (頭のコメントの終わり)
  groups = import ../lib/groups.nix;

  # dotfiles の現在の版番号 (リポジトリ直下の VERSION と一致させる)
  currentVersion = import ../lib/version.nix;

  # やめた段の switch (ADR 057 の ② AI の道具・③ 個人の道具)。書いたホストは評価で止め、道具の switch を書くよう案内する
  removedTier =
    name: tools:
    lib.mkRemovedOptionModule [ "dotfiles" name "enable" ] ''
      段の switch (dotfiles.${name}.enable) はやめました。設定グループは minimum・all の 2 つ (道具の集合) になりました
      (dotfiles-private の ADR 109)。group = "minimum"; にして、使う道具の switch (${tools} など) をホストのファイルに書いてください
      (dotfiles の nix/README.md の「設定グループ」の「前のグループから移す」)。
    '';

  # winget のアプリ (版を固定しない。入っていなければ入れるだけ。win/README.md の「winget のアプリ」) の switch。読むのは Windows の runner
  # だけ (手順 step)。既定は all で win/ を配るマシンだけ on (lib/groups.nix の表と同じ。tests/groups.nix が突き合わせる)
  wingetAppOption =
    {
      key,
      name,
      package,
      step,
      install,
    }:
    lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に ${name} (winget の `${package}`) が入っていなければ入れるマシンか。既定はグループで決まる (all なら win/ を配る
        マシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        読むのは Windows の runner だけ (手順 `${step}`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.${key}` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の
        `[tools]` に `${key} = true` を書く (all のホストで入れたくなければ false)。版は固定しない (アプリが自分で上げるか、winget upgrade で
        上げる。winget pin も足さない)。${install} (win/README.md の「winget のアプリ」)。

        false に戻しても、入れたものは消さない (runner が見なくなるだけ)。
      '';
    };

  # やめた道具の switch (旧 herdr をやめたときの dotfiles.herdr.enable・dotfiles.devTracker.inbox.enable)。removedTier と違って評価を
  # 止めない (dotfiles-private のホストの多くが書いている。止めると、ホストのファイルを直すまで全部のホストの setup が通らない)。
  # 何もしない option として受け、書いたホストには消すよう警告する (下の config.warnings)。既定を持たないので、書かなければ値も
  # 警告も無い。値はどこからも読まない (読むと「値が無い」で止まる)
  retiredSwitch =
    what:
    lib.mkOption {
      type = lib.types.bool;
      visible = false;
      description = "やめた switch (${what})。書いても何もしない (書いたホストには消すよう警告する)。";
    };

  # やめた switch を書いたホストへの警告 (option の path → 文)
  retiredWarnings = [
    {
      path = [
        "dotfiles"
        "herdr"
        "enable"
      ];
      text = ''
        dotfiles.herdr.enable はやめました (旧 herdr の TUI。herdr の包み・設定・abbr・herdr の skill と、ssh の agent の固定名の仕組み)。
        書いても何も入らないので、ホストのファイルからこの行を消してください。hc (herdr-core) は dotfiles.herdrCore.enable、
        Windows の herdr-app・herdr-core は dotfiles.wsl.windowsFiles.herdr.enable のままです (nix/README.md の「旧 herdr をやめた」)。
      '';
    }
    {
      path = [
        "dotfiles"
        "devTracker"
        "inbox"
        "enable"
      ];
      text = ''
        dotfiles.devTracker.inbox.enable はやめました (旧 herdr のハブ ~/h の見回り役の systemd の user service pjp-dev-tracker-inbox)。
        書いても何も置かないので、ホストのファイルからこの行を消してください (旧名の dotfiles.claude.devTracker.inbox.enable も)。
        前に置いた unit は、次の switch で home-manager が止めて消します (nix/README.md の「旧 herdr をやめた」)。
      '';
    }
  ];
in
{
  # 1Password は WSL 専用の dotfiles.wsl.onePassword.enable だったのを、WSL 以外でも使えるよう
  # dotfiles.onePassword.enable へ出した (ADR 022)。ローカル flake (git 管理外) に旧名が残っていても
  # 評価が止まらないよう、旧名は新しい名前へ渡して警告を出す。
  imports = [
    (lib.mkRenamedOptionModule
      [ "dotfiles" "wsl" "onePassword" "enable" ]
      [ "dotfiles" "onePassword" "enable" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "privateSkills" "enable" ]
      [ "dotfiles" "privateSkills" "enable" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "devTracker" "enable" ]
      [ "dotfiles" "devTracker" "enable" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "devTracker" "inbox" "enable" ]
      [ "dotfiles" "devTracker" "inbox" "enable" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "notion" "profile" ]
      [ "dotfiles" "notion" "profile" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "notion" "routes" ]
      [ "dotfiles" "notion" "routes" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "notion" "override" ]
      [ "dotfiles" "notion" "override" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "notion" "tokens" ]
      [ "dotfiles" "notion" "tokens" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "gitViaGh" "enable" ]
      [ "dotfiles" "agents" "gitViaGh" "enable" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "iacGuard" "enable" ]
      [ "dotfiles" "agents" "iacGuard" "enable" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "videoOffer" "autoStart" "enable" ]
      [ "dotfiles" "agents" "videoOffer" "autoStart" "enable" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "heavyJobs" "limitPercent" ]
      [ "dotfiles" "agents" "heavyJobs" "limitPercent" ]
    )
    (lib.mkRenamedOptionModule
      [ "dotfiles" "claude" "sshAgentNotice" "extraCommands" ]
      [ "dotfiles" "agents" "sshAgentNotice" "extraCommands" ]
    )
    (removedTier "aiTools" "claude.enable・dotfiles.herdrCore.enable")
    (removedTier "personalAccounts" "dotfiles.ntn.enable・dotfiles.git.identity.enable・onePassword.enable")
  ];

  options.dotfiles.minVersion = lib.mkOption {
    type = lib.types.nullOr (
      lib.types.strMatching "(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)"
    );
    default = null;
    example = "1.0.0";
    description = ''
      このホスト定義が要求する dotfiles の最小バージョン (SemVer `MAJOR.MINOR.PATCH`)。
      現在の clone の版 (`nix/lib/version.nix`) がこの版未満なら評価を止めて更新を案内する。
      `mkHome` の引数 (`minVersion = "1.0.0";`) に書くと未知引数・未知 option 検査より先に評価される。
      `modules` 経由 (`dotfiles.minVersion = "1.0.0";`) で指定された場合も `assertions` で同じ検査を行う。
    '';
  };

  config.warnings = map (w: w.text) (
    builtins.filter (w: (lib.getAttrFromPath w.path options).isDefined) retiredWarnings
  );

  config.assertions = [
    {
      assertion =
        config.dotfiles.minVersion == null
        || builtins.compareVersions currentVersion config.dotfiles.minVersion >= 0;
      message = "このホスト定義には dotfiles v${toString config.dotfiles.minVersion} 以上が必要です (現在の clone は v${currentVersion})。~/dotfiles/setup --self-update --update を実行してください";
    }
  ];

  options.dotfiles.group = lib.mkOption {
    # 値は minimum・all (lib/groups.nix の groups)。やめたグループ (ADR 057 の personal・company・client) と知らない名前は、apply が
    # 案内を出して評価を止める (enum の型の誤りの文では、何に書き直すかが出ないため)
    type = lib.types.str;
    apply = groups.checkGroup;
    default = "minimum";
    example = "all";
    description = ''
      このホストの設定グループ (dotfiles-private の docs/adr/109_host_groups_minimum_all_*)。グループは道具の集合で、グループに入る
      道具の switch は全部既定で on、入らない道具は既定で off になる。表は lib/groups.nix、グループごとの既定は nix/groups.md。

      | グループ | 入る道具 |
      | --- | --- |
      | minimum (既定) | どの PC にも初めからあってほしいもの: switch の無い基本の道具 (shell・starship・git・ssh・vim・tmux・CLI・mise・direnv・python) と、`osCaBundle.enable`・`cleanup.enable` |
      | all | 道具を全部 (minimum の全部と、ほかの道具の switch の全部) |

      ほとんどのホストは minimum にして、使う道具をホストのファイルで足す (`claude.enable = true;` など)。グループを書かないホストは
      minimum。グループに入る道具でも、そのマシンの環境 (WSL か・win/ を配るか・Linux か) で効かないものは既定で off になる
      (`exeExecTrace` は WSL だけ、Windows の道具は `wsl.windowsFiles.enable` のマシンだけ、など)。

      mkHome の引数で `group = "minimum";` のように選ぶ (dotfiles-private に登録したファイルか、ローカル flake の tmp)。どれも option の
      既定なので、ホストのファイルはどの道具も素の値で上書きできる。値は `~/.local/state/dotfiles/group.json` (home/modules/group.nix) に
      落ち、setup は off の道具の手順を飛ばす。書き方と、前のグループ (personal・company・client。ADR 057) から移す行は nix/README.md
      「設定グループ」。
    '';
  };

  options.dotfiles.git.identity.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.group == "all";
    defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
    example = false;
    description = ''
      git の名前とメールを個人のアカウントにするか (home/modules/git.nix)。true なら `user.name`・`user.email` を pollenjp にし、
      `~/workdir/github.com/pollenjp-sub` の下の repo だけ pollenjp-sub にする。既定はグループで決まる (all なら on、minimum なら off)。

      false なら名前もメールも書かない。そのホストで使う名前とメールを、ホストの modules に
      `programs.git.settings.user = { name = "…"; email = "…"; };` で書く (書かなければ git は commit の前に止まり、
      「Please tell me who you are」と出す。別の名前で commit してしまうことは無い)。
    '';
  };

  options.dotfiles.onePassword.enable = lib.mkOption {
    type = lib.types.bool;
    default =
      config.dotfiles.group == "all"
      && (!config.dotfiles.wsl.enable || config.dotfiles.wsl.onePassword.windowsUserName != null);
    defaultText = lib.literalExpression ''config.dotfiles.group == "all" && (!config.dotfiles.wsl.enable || config.dotfiles.wsl.onePassword.windowsUserName != null)'';
    example = true;
    description = ''
      1Password を使うか。WSL (`wsl.enable = true`) ならホスト側 Windows の、それ以外のマシンなら
      そのマシンの 1Password を使う。既定はグループで決まる (all なら on、minimum なら off)。ただし WSL では、署名の道具の場所を
      組み立てる Windows のユーザー名 (`wsl.windowsUserName`) を書いたマシンでだけ、all の既定で on になる。

      true のとき、git の署名を 1Password の鍵で行う:

      - `gpg.format = ssh`、`commit.gpgSign = true` (署名を既定にする)
      - `gpg.ssh.defaultKeyCommand` で ssh-agent の鍵から名前に "Signing" を含むものを選ぶ
      - 署名のプログラム (`gpg.ssh.program`):
        - WSL: Windows 側の op-ssh-sign-wsl.exe (パスは `wsl.onePassword.windowsUserName` から組み立てる)。
          ssh / ssh-add も Windows 側の実体へ差し替える (home/modules/ssh.nix)
        - それ以外: home-manager の既定 (openssh の ssh-keygen)。`SSH_AUTH_SOCK` のエージェントで
          署名するので、手元では 1Password の SSH エージェント、ssh 先では転送されてきたエージェントの
          同じ鍵で署名できる。`SSH_AUTH_SOCK` を 1Password へ向けるのは system の側
          (NixOS の laptop は nixos-config の ADR 009)

      false のときは署名関連の設定を一切書き出さない。1Password の無いマシンで
      `commit.gpgSign = true` だけが残ると、署名鍵が見つからず `git commit`
      そのものが失敗するため。
    '';
  };

  options.dotfiles.opReason.sshRelay = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default =
        config.dotfiles.group == "all"
        && config.dotfiles.onePassword.enable
        && config.dotfiles.wsl.enable
        && !config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.onePassword.enable && config.dotfiles.wsl.enable && !config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        op-reason (自作の OSS。WSL の op の wrapper) の SSH の中継 (`op-reason.exe --ssh-agent`。1Password の SSH agent の前に
        立ち、鍵を使う呼び出しごとに「誰が・何のために」を窓に出して許可させる) を、WSL の側で使うマシンか。既定はグループで決まる
        (all なら、下の使えるマシンで on。minimum なら off で、ssh は 1Password の agent に直に行く)。使えるのは、Windows の受け持ちを runner に切り替えた WSL +
        1Password のマシン (`wsl.enable`・`onePassword.enable` が true で `wsl.windowsFiles.enable` が false) だけ (ほかで true に
        すると評価で止まる)。

        Windows の側は、Windows の runner (`dotfiles apply`) が、ホストの値 (`win/hosts/*.toml`) の `[tools] opReasonSshRelay = true`
        で置く (win/README.md の「SSH の中継」)。同じ PC で両方を on にする (片方だけだと、中継を通らないのに窓の知らせが出る・
        WSL の ssh だけが中継に向くなど食い違う):

        - runner の手順 op-reason が、`Install-OpReason.ps1 -SshRelay <モード>` で、op-reason 0.7.0 の CLI
          (`op-reason.exe --settings check`・`set`) を打ち、op-reason 自身の task (`\op-reason-ssh-relay-<SID>`。trigger は logon と
          1 分ごと) で中継を起こす。0.6.0 までの task (`\pjp\op-reason-ssh-relay`) は 1 回だけ消して移す。版を上げるときは中継を
          止めて入れ替え、起こし直す (中継が窓を開いている間は止めない)
        - runner の手順 ssh-config が、中継が答えるのを見てから、Windows の `%USERPROFILE%\.ssh\config.d\` の最初に読まれる
          ファイル (`00-op-reason-ssh-relay.ssh_config`) に、どの接続先にも効く `IdentityAgent` (中継の pipe) を書く。Windows の
          ssh.exe (herdr-app の example-laptop へのつなぎ・pf も) は中継を通る

        この option が true のマシンでは:

        - WSL の `ssh` の wrapper (`~/.local/bin/ssh`) は `ssh.exe` でなく `op-reason-ssh` を起こす (呼び出しの事実を中継へ渡す。
          git・rsync も PATH の ssh なので通る)。`ssh-add` は今のまま
        - Claude の hook (ssh-agent-notice) は、ssh の前に「op-reason の窓が出る」と知らせ、理由 (`OPREASON_SSH_REASON`) を
          付けるよう Claude に言う

        中継が動いていなければ、ssh は鍵を使えない (黙って 1Password に直に回らない)。1 回だけ 1Password に直につなぐ書き方と、
        中継の起こし直し方は win/README.md の「SSH の中継」。false に戻すと、次の setup が wrapper を `ssh.exe` に戻す (Windows の
        側は、ホストの値の opReasonSshRelay を外した次の `dotfiles apply` が task と `IdentityAgent` のファイルを消す)。
      '';
    };

    mode = lib.mkOption {
      type = lib.types.enum [
        "per-call"
        "show-only"
      ];
      default = "per-call";
      example = "show-only";
      description = ''
        中継のモード (`op-reason.exe --ssh-agent --mode <mode>`)。`per-call` は op-reason の窓で呼び出しごとに許可する
        (1Password はロックを解いた後に中継を 1 回承認するだけ。1Password の設定は「アプリケーションおよびターミナルセッション」
        のまま)。`show-only` は決めるのが 1Password の画面のままで、op-reason の窓は誰が・何のためにを並べて見せるだけ
        (1Password を「リクエストごと」にする人向け)。この値は WSL の側 (hook の文) に効く。中継そのもののモードは、Windows の
        runner のホストの値の `[opReason] sshRelayMode` (同じ値にする。替えると、次の `dotfiles apply` が task を置き直して中継を
        起こし直す)。
      '';
    };
  };

  options.dotfiles.claude = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all";
      defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
      example = false;
      description = ''
        Claude Code 一式を入れるか。既定はグループで決まる (all なら on、minimum なら off)。

        true のとき入るもの: `~/.claude` の CLAUDE.md・hook・skill・agent・command・status line と、`~/.local/state/dotfiles/` の
        Claude Code 向けの state (home/modules/claude.nix)、`claude-<名前>` のコマンド、fish・bash の abbr / alias の `c`。setup の
        手順では、mise の claude (bootstrap-mise.sh) と bootstrap-claude-* (plugin・hook と status line の登録・env・footer の
        リンク・skillOverrides・アカウントの dir)。

        false なら、どれも入れない (setup は bootstrap-claude-* を飛ばし、mise の claude を入れない。前に入れたものは消さない)。
        minimum のホストで使うなら、そのホストで `claude.enable = true;` を書く (agent-skills-private・cc-pages・herdr は入らない)。
        `git-via-gh.json` (setup の取得が gh を使うか) は Claude Code によらず書く。
      '';
    };

    tokens = lib.mkOption {
      # 型は anything にし、形 (表か・名前・知らないキー・label・item) は lib/claude-tokens.nix の assertions (home/modules/claude.nix が
      # 渡す) だけで見る。attrsOf submodule・str などの型の誤りの文は定義の値をそのまま出すので、宣言に token の値を書いてしまったとき
      # (`claude.tokens.alt = "sk-ant-…"`・`{ token = "sk-ant-…"; }`) に、評価の誤りの文から端末や CI のログへ値が出る。値は表で、キーは
      # 2 つ:
      #   label  token の呼び名。同じ token (1 回の claude setup-token で出したもの) を置いたホスト・アカウントで同じにする (棚卸しは
      #          呼び名で同じ token の置き場を並べ、回すときはその全部で貼り直す)。書かなければアカウントの名前。英小文字・数字で始め、
      #          英小文字・数字・. - _ だけで 64 字まで
      #   item   元の token を置いた 1Password の参照。欄まで書く (op://<vault の ID>/<項目の ID>/<欄の ID>。セクションがあれば
      #          op://<vault>/<項目>/<セクション>/<欄>)。pjp-op-ref が出す ID の形の参照で、値ではない。分かるまで書かない (null)。
      #          dotfiles は読まない。棚卸しが並べ、token を回す人がどの欄の値を貼るかを引く (op read '<item>' | claude-account set-token <名前>)
      type = lib.types.anything;
      default = { };
      example = lib.literalExpression ''
        {
          default = { };          # 素の claude (~/.claude) が token で起きる
          personal = { };         # 既定のアカウント claude-personal が token で起きる
          "alt" = {                # claude-account add alt --mode token で足したアカウント
            item = null;
          };
        }
      '';
      description = ''
        このホストのどのアカウントに、どの `claude setup-token` の token を置いたかの宣言。キーはアカウントの名前 (claude-account の
        名前と同じ形。英小文字・数字で始まり、英小文字・数字・- と _ だけで 32 字まで。account・selector は使えない)。値 (token) は
        ここに書かない。

        - `default`: 素の `claude` (`~/.claude`)。宣言すると、素の `claude` が `~/.config/claude-accounts/default.env` の token で起きる
          (`CLAUDE_CONFIG_DIR` は付けない)。wrapper `~/.local/share/claude-account/bin/claude` を置き、login の環境の PATH の頭と、
          対話のシェルの PATH の頭 (mise の後) に足す。宣言の無いホストの素の `claude` は今のまま (`/login` の資格情報)
        - 既定のアカウント (`personal`・`work`): 宣言すると、このホストではそのアカウントが token のアカウントになる (`claude-<名前>` が
          `~/.config/claude-accounts/<名前>.env` の token で起き、`claude-account` の list・check・set-token・audit も token として扱う。
          `~/.claude-<名前>` は今までどおり dotfiles が作る)。宣言の無いホストは今のまま subscription (`/login`)。T3 Code を入れるホストの
          `t3` は宣言できない (T3 Code は `claude-t3` の launcher を通らずに Claude を起こすので、token が届かない。評価で止まる)
        - ほかの名前: `claude-account add <名前> --mode token` で足したアカウント。宣言はアカウントを作らない (作るのは add)

        値は表で、書けるのは `label` (token の呼び名。同じ token を置いたホスト・アカウントで同じにする。書かなければアカウントの名前。
        英小文字・数字で始め、英小文字・数字・`.`・`-`・`_` だけで 64 字まで) と `item` (元の token を置いた 1Password の欄までの参照
        `op://<vault の ID>/<項目の ID>/<欄の ID>`。値ではない。分かるまで書かない) だけ。

        token の値は各ホストの `~/.config/claude-accounts/<名前>.env` に、ユーザーが自分の端末で `claude-account set-token <名前>` で
        入れる (入れた時刻を `~/.local/state/claude-accounts/tokens.json` に控える)。Claude は値を読まない・書かない・出さない
        (dotfiles-private の docs/adr/082_claude_token_accounts_*・docs/adr/123_claude_token_watch_*・docs/adr/136_default_account_token_*)。

        home/modules/claude.nix が `~/.local/state/dotfiles/claude-tokens.json` に書き出す (宣言が無くても `{"accounts":{}}` を
        置く。Claude Code を入れるホストだけ):

            {"accounts": {"alt": {"item": null, "label": "alt"}}}

        `claude-account audit` がこれを読み、ホストの実際のアカウント・token のファイルの有る無しと権限・入れた時刻・経った日数を、値を
        見ずに並べて判定 (ok・回す・入れる・直す・宣言漏れ) を出す。入れてから 330 日を超えた・入れた時刻の控えが無い token は「回す」。
        表でない・名前の形が違う・知らないキー・label・item の形が違うと評価で止まる (止めるときの文に、書いた字は出さない。型を anything に
        して形を assertions だけで見るのは、型の誤りの文が値を出すため)。

        mkHome の引数 (`claude.tokens = { … };`) でも、modules (`dotfiles.claude.tokens`) でも書ける。書き方は nix/README.md の
        「claude の token の置き場を宣言する」。
      '';
    };
  };

  options.dotfiles.privateSkills.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.group == "all";
    defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
    example = false;
    description = ''
      private な skill 置き場 (pollenjp/agent-skills-private、旧 pollenjp/claude-skills) を clone して各エージェントへ展開するか。
      既定はグループで決まる (all なら on、minimum なら off)。`claude.enable`・`agy.enable`・`codex.enable` のいずれか 1 つ以上が要る
      (すべて false のマシンで true にすると評価で止まる)。

      false なら setup は clone も展開もしない (前に clone したものと配置したものは消さない)。Dev Tracker
      (`devTracker.enable`) は agent-skills-private の skill を使うので、これが要る。
    '';
  };

  options.dotfiles.devTracker = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all";
      defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
      example = true;
      description = ''
        このマシンで Notion Dev Tracker (pjp-dev-tracker skill) を使うか。

        1 つの値から 2 つが決まる:

        - `~/.claude/CLAUDE.md`・`~/.gemini/AGENTS.md`・`~/.codex/AGENTS.md` の「タスク管理」の節 (files/agents/INSTRUCTIONS.dev-tracker.md)。
          false なら連結しない。節だけが残るとエージェントが無い skill を探しに行くため
        - `~/.local/state/dotfiles/claude-skill-overrides.json` / `agy-skills.json` / `codex-skills.json` の無効 skill 制御。
          false なら `pjp-dev-tracker` が各エージェントの一覧から消える。

        既定はグループで決まる (all なら on、minimum なら off)。skill (`pjp-dev-tracker`) は agent-skills-private にあるので、
        `dotfiles.privateSkills.enable` が要る (false のマシンで true にすると評価で止まる)。
      '';
    };

    # やめた (旧 herdr のハブの見回り役。上の retiredSwitch)
    inbox.enable = retiredSwitch "旧 herdr のハブの見回り役 pjp-dev-tracker-inbox";
  };

  options.dotfiles.notion = {
    profile = lib.mkOption {
      type = lib.types.nullOr (lib.types.strMatching "[a-z0-9][a-z0-9_-]*");
      default = null;
      example = "personal";
      description = ''
        Notion へ書く skill (agent-skills-private の pjp-dev-tracker・pjp-notion-authoring・
        pjp-docs-to-notion・pjp-scan-to-notion) が、このマシンで既定に使う宛先のプロファイル名。

        宛先は作業中の repo で決まる: このマシンの routes → profiles.toml の [routes] → この既定。
        規則に当たらない repo (OSS の clone など) と repo の外 (スキャンのフォルダなど) でこれを使う。

        null (既定) のマシンでは、規則に当たらない repo と repo の外で skill が止まる。
        `devTracker.enable = true` なのに null のマシンでは、評価のたびに警告が出る (home/modules/agents.nix)。

        home/modules/agents.nix が `~/.local/state/dotfiles/notion.json` に書き出し、
        agent-skills-private の resolver がそれを読む。反映は home-manager switch。
      '';
    };

    routes = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      example = lib.literalExpression ''
        {
          "pollenjp/*" = "work";
          "pollenjp/some-repo" = "personal";
        }
      '';
      description = ''
        このマシンだけの宛先の規則。作業中の repo (origin の owner/repo) から、使うプロファイルの名前を決める。
        キーは "owner/*" か "owner/repo"、値は profiles.toml にあるプロファイルの名前。
      '';
    };

    override = lib.mkOption {
      type = lib.types.attrsOf jsonValue;
      default = { };
      example = lib.literalExpression ''
        {
          personal = {
            scanData = "https://app.notion.com/p/…";
            devTracker = null;
          };
        }
      '';
      description = ''
        プロファイルの値を、このマシンだけ差し替える。外側のキーはプロファイルの名前で、
        中のキーは profiles.toml と同じ (workspace.id / defaultParent / scanData / devTracker.hub /
        devTracker.linkFromRepo など)。
      '';
    };

    tokens = lib.mkOption {
      type = lib.types.attrsOf (
        lib.types.submodule {
          options = {
            kind = lib.mkOption {
              type = lib.types.enum [
                "integration"
                "personal"
              ];
              example = "personal";
              description = ''
                そのプロファイルの API キーの種類 (`integration` または `personal`)。
              '';
            };
            item = lib.mkOption {
              # 欄まで書いた op://<vault>/<項目>/<欄> (セクションがあれば op://<vault>/<項目>/<セクション>/<欄>) だけを受ける。
              # 形は型 (strMatching) でなく lib/notion-tokens.nix の assertions (home/modules/agents.nix が渡す) で確かめる。
              type = lib.types.nullOr lib.types.str;
              default = null;
              example = lib.literalExpression ''"op://<vault の ID>/<項目の ID>/<欄の ID>"'';
              description = ''
                元の値を置いた 1Password の参照。欄まで書く: `op://<vault の ID>/<項目の ID>/<欄の ID>`。値ではない。分かるまで null。
              '';
            };
          };
        }
      );
      default = { };
      example = lib.literalExpression ''
        {
          personal = {
            kind = "integration";
            item = null;
          };
        }
      '';
      description = ''
        このマシンで Notion の API キーを使うプロファイルと、その種類の宣言。キーはプロファイルの名前。値 (token) はここに書かない。

        home/modules/agents.nix が `~/.local/state/dotfiles/notion-tokens.json` に書き出す
        (`claude.enable || agy.enable || codex.enable || privateSkills.enable` のホスト)。
        `~/dotfiles/setup --update` の bootstrap-notion-tokens.sh がこれを読み、`~/.config/pjp/env` を値を出さずに確かめて知らせる。

        mkHome の引数 (`notion.tokens.personal = { … };`) でも、modules (`dotfiles.notion.tokens`) でも書ける。
      '';
    };
  };

  options.dotfiles.agents = {
    gitViaGh.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      example = false;
      description = ''
        エージェント (Claude Code・Antigravity・Codex) のセッションの git と、自分のターミナルの fetch 系の abbr / alias と、
        setup の取得が GitHub と通信するとき、gh の資格情報で HTTPS を使うか。false なら今までどおり ssh を通る。
        herdr-core を入れる Linux のホスト (dotfiles.herdrCore.enable) では、hc の core の env にも同じ組を足す
        (hc exec・hc run の子と、core が立てる端末の素の git も GitHub へ gh の HTTPS で出る。home/modules/herdr-core.nix)。

        値は `~/.local/state/dotfiles/git-via-gh.json` (home/modules/agents.nix) に落ちる。
      '';
    };

    videoOffer.autoStart.enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      example = true;
      description = ''
        設計を出したとき・PR を作ったときに、解説動画の短尺を答えを待たずに裏の subagent で作り始めるか
        (agent-skills-private の pjp-video-explainer-offer)。false (既定) なら作る前に聞く (ADR 023)。

        値は `~/.local/state/dotfiles/video-offer.json` (`{"autoStart": <bool>}`) に落ち (home/modules/agents.nix)、
        hook (`video-offer-nudge.sh`) と skill が読む。
      '';
    };

    heavyJobs.limitPercent = lib.mkOption {
      type = lib.types.ints.between 1 100;
      default = 70;
      example = 40;
      description = ''
        重い処理が使ってよい CPU とメモリの上限を、このマシン全体に対する割合 (%) で決める (ADR 043)。
        値は `~/.local/state/dotfiles/heavy-jobs.json` (`{"limitPercent": <値>}`) に落ち (home/modules/agents.nix)、
        pjp-heavy-jobs の `scripts/limit.sh` が読む。
      '';
    };

    sshAgentNotice.extraCommands = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "nix run .#vm" ];
      description = ''
        中で ssh を打つ道具のうち、エージェントが Bash で打つ前に「🔑 1Password の承認が出るかも」と知らせるもの
        (hook の files/claude/hooks/ssh-agent-notice.sh。ADR 029)。

        値は `~/.local/state/dotfiles/ssh-agent-notice.json` (`{"extraCommands": [...]}`) に落ち (home/modules/agents.nix)、hook が読む。
      '';
    };

    iacGuard.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      example = false;
      description = ''
        エージェントが Bash で打つ terraform・tofu・terragrunt の操作のうち、実物 (資源か state) を変えるもの
        (apply・destroy・import・state rm など) を、打つ前に止めるか (hook の files/claude/hooks/install-iac-guard.sh)。既定は true (止める)。

        値は `~/.local/state/dotfiles/iac-guard.json` (`{"enable": <bool>}`) に落ち (home/modules/agents.nix)、hook が読む。
      '';
    };
  };

  options.dotfiles.cleanup.enable = lib.mkOption {
    type = lib.types.bool;
    default = true;
    example = false;
    description = ''
      使わなくなった Nix の store path・古い世代と、mise の使っていない版を、
      週 1 回自動で消すか (home/modules/cleanup.nix)。minimum の道具 (どのグループでも既定で on)。

      - Nix: home-manager の nix.gc で `nix-collect-garbage --delete-older-than 14d`。
        14 日より古い世代は消え、そこへはロールバックできなくなる
      - mise: `mise prune --yes` と、mise の downloads/ に残った 7 日より古いアーカイブの削除

      どちらも systemd の user timer (darwin は launchd の agent) で動き、マシンを
      止めていて逃した回は次の起動時に走る。止めたいマシンは、そのホストの modules
      (dotfiles-private に登録したファイルか、ローカル flake の tmp) で false にする。
    '';
  };

  options.dotfiles.mise = {
    minimumReleaseAge = lib.mkOption {
      type = lib.types.strMatching "[0-9]+d";
      default = "9d";
      example = "14d";
      description = ''
        mise が入れる版の遅延。公開からこれだけ経っていない版は取らない (npm / pnpm の minimumReleaseAge と同じく、
        出たばかりの版を掴まないため)。日の単位 (`<数>d`) だけを受け付ける (下の上書きが終わる日を日で数えるため)。

        nix/scripts/bootstrap-mise.sh が `~/dotfiles/setup --update` のたびに、`~/.config/mise/config.toml` の
        `[settings] minimum_release_age` へ書く (下の releaseAgeOverrides の上書き中は、その上限の日時を書く)。
        claude だけは 1d に縮めて入れる (この値の方が短ければこの値)。

        値は `~/.local/state/dotfiles/mise-release-age.json` (home/modules/mise-release-age.nix) に落ち、
        bootstrap-mise.sh が読む。config.toml は mise が実行時に書き換えるので Nix では置かない。反映は
        `~/dotfiles/setup --update` で、`home-manager switch` だけでは config.toml に届かない。
      '';
    };

    releaseAgeOverrides = lib.mkOption {
      type = lib.types.listOf (
        lib.types.submodule {
          options = {
            from = lib.mkOption {
              type = calendarDate;
              example = "2026-10-22";
              description = "上書きを始める日 (Asia/Tokyo)。この日は遅延 0d と同じに新しい版を取る。";
            };
            zeroDays = lib.mkOption {
              type = lib.types.ints.positive;
              default = 1;
              example = 3;
              description = ''
                遅延 0d を続ける日数 (from の日を含む)。取る版の上限は from + zeroDays − 1 の日の終わり。
              '';
            };
            reason = lib.mkOption {
              type = lib.types.str;
              default = "";
              example = "脆弱性の修正版を入れる";
              description = "setup の出力と警告に出す理由。";
            };
          };
        }
      );
      default = [ ];
      example = lib.literalExpression ''
        [
          {
            from = "2026-10-22";
            zeroDays = 3;
            reason = "脆弱性の修正版を入れる";
          }
        ]
      '';
      description = ''
        期間を区切って minimumReleaseAge を緩める上書きの list。項目は「from の日から zeroDays 日 (from の日を含む)
        のうちに出た版まで取る」と読む: その zeroDays 日は遅延 0d と同じに新しい版を取り、その後は取る版の上限を
        据え置いたまま遅延が 1 日ずつ伸び、上限 + minimumReleaseAge を過ぎると上書きが無いときと同じに戻る
        (終わった項目。zeroDays = 3・既定 9d なら、from の 11 日後の終わりで終わる)。

        日付は Asia/Tokyo で読む。今日の日付は Nix の評価では読めないので、終わったかどうかは
        nix/scripts/bootstrap-mise.sh が `~/dotfiles/setup --update` のたびに決める:

        - from が今日より先の項目と、終わった項目は写さない
        - 残った項目のうち上限がいちばん新しいものを `minimum_release_age` に書く
          (`2026-10-24T23:59:59+09:00` の形)。残りが無ければ minimumReleaseAge を書く
        - 上書きのあいだは setup の出力に 1 行出す。入っている tool は上げない (新しい版は `mise up` で入れる)
        - claude も、上限の方が 1d より新しい版を取るあいだは上限で入れる
        - 終わった項目が残っていれば setup の警告のまとめに出す (写さないので害は無い。書いた所から消す)

        登録した全 PC に効かせるなら dotfiles-private の `nix/shared/*.nix` (lib/private-hosts.nix が登録した
        全ホストに足す)、1 台だけならそのホストの modules (dotfiles-private の `nix/hosts/<ホスト>.nix` か、
        ローカル flake の tmp。mkHome の引数ではない) に書く。list は書いた所どうしでつながる。書き方は
        nix/README.md の「遅延 (minimum_release_age) を期間付きで緩める」。
      '';
    };
  };

  options.dotfiles.cursorAgent.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.group == "all";
    defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
    example = true;
    description = ''
      cursor-agent (Cursor の CLI) を mise で入れるか。既定はグループで決まる (all なら on、minimum なら off)。minimum のホストで
      入れるなら、そのホストの modules
      (dotfiles-private の `nix/hosts/<ホスト>.nix` か、ローカル flake の tmp。mkHome の引数ではない) で true にする。

      - true: nix/scripts/bootstrap-mise.sh が `~/dotfiles/setup --update` のたびに、出てから claude と同じ遅延
        (1d。dotfiles.mise.releaseAgeOverrides の上書き中は上限) を過ぎた一番新しい版を決め、mise の宣言
        `~/.config/mise/conf.d/dotfiles-cursor-agent.toml` に版そのものを書いて入れる (雛形は
        files/mise/conf.d/cursor-agent.toml)。版を指すので、どのディレクトリの素の `mise install` も遅延で落ちない
      - false: 宣言を置かない (setup が前に書いた宣言は消す)。mise は cursor-agent を知らず、素の `mise install` も
        触らない。入っている版は消さず、dotfiles.cleanup.enable のマシンなら週 1 回の掃除の `mise prune` が消す。今すぐ
        消すなら `mise uninstall --all cursor-agent`

      値は `~/.local/state/dotfiles/cursor-agent.json` (home/modules/cursor-agent.nix) に落ち、bootstrap-mise.sh が読む。
      反映は `~/dotfiles/setup --update` で、`home-manager switch` だけでは宣言も版も変わらない。書き方と、on にする行を
      足す順番 (この option を持つ本体が先) は nix/README.md の「`cursor-agent` も mise に置いている理由」。
    '';
  };

  options.dotfiles.t3Code = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default =
        config.dotfiles.group == "all" && pkgs.stdenv.hostPlatform.isLinux && config.dotfiles.claude.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && pkgs.stdenv.hostPlatform.isLinux && config.dotfiles.claude.enable'';
      example = true;
      description = ''
        T3 Code の CLI (`t3`) と、そのサーバーを常駐させる systemd の user service (`t3code.service`) を、dotfiles が固定した版で入れ、
        `~/.t3/userdata/settings.json` の決めたキー (Claude の home・新しいスレッドの既定) を合わせるマシンか。既定はグループで決まる
        (all なら Linux で `claude.enable` も true のとき on。minimum なら off で、入れるホストが、そのホストの modules (dotfiles-private の
        `nix/hosts/<ホスト>.nix` か、ローカル flake の tmp。mkHome の引数ではない) で true を書く)。効くのは Linux で `claude.enable` も true のマシンだけ (claude の
        アカウント `t3` を前提にする)。

        true のとき home/modules/t3-code.nix が、公式の配布物 (nix/pkgs/t3-code。版と sha256 を固定) を t3 の公式の installer と同じ
        置き場所 `~/.t3/runtime/versions/<版>/` へ写し、`~/.local/bin/t3` の launcher と `~/.config/systemd/user/t3code.service` を、
        t3 が自分で書くものと同じ中身で置く (`t3 up`・`t3 connect` が書き換えない)。claude-account の既定のアカウントに `t3`
        (`claude-t3`・`~/.claude-t3`) を足す。settings.json のキーは setup の手順 bootstrap-t3-code.sh (`# tool: t3Code`) が合わせ、
        状態 (service・nix-ld・linger・claude-t3 のログイン・T3 Connect) を出す。NixOS では `programs.nix-ld.enable` が要る
        (配布物は FHS の動的リンクの実行ファイル)。ログインと T3 Connect のサインインは手で打つ (nix/README.md の「T3 Code」)。

        false に戻しても、`~/.t3` (runtime・userdata) は消さない。unit と launcher は home-manager が外す。
      '';
    };

    clearClaudeEntrypoint = lib.mkOption {
      type = lib.types.bool;
      default = false;
      example = true;
      description = ''
        T3 Code の Claude (settings.json の `providerInstances.claudeAgent.environment`) に `CLAUDE_CODE_ENTRYPOINT=""` を渡すか。
        T3 は既定で `t3-code` を渡し、Claude はそれを課金の向きに使う。クレジットを使う間 (2026-11-25 まで) だけ空にして通す手当てで、
        期限の後は false に戻す。false のときは、setup がその要素を settings.json から外す。効くのは `t3Code.enable` のマシンだけ。
        Windows の側はホストの値の `[t3Code] clearClaudeEntrypoint`。
      '';
    };
  };

  options.dotfiles.ccPages.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.group == "all";
    defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
    example = false;
    description = ''
      cc-pages (cc-page のページを見せるローカル web ビューア。private な pollenjp/cc-pages) を入れるか。既定はグループで決まる
      (all なら on、minimum なら off)。

      true のとき、home/modules/cc-pages.nix が systemd の user service (cc-pages.service) と、port を選んだマシンの
      `~/.config/cc-pages/config.toml` を置き、setup の bootstrap-cc-pages.sh が clone・build して daemon を起こす。false なら
      どちらも置かず、setup は bootstrap-cc-pages を飛ばす (前に build した `~/bin/cc-pages` と clone は消さない)。
    '';
  };

  options.dotfiles.ccPages.port = lib.mkOption {
    # types.port は 0 も通す。0 だと cc-pages は空いている port を選び、返すリンクが合わない
    type = lib.types.nullOr (lib.types.ints.between 1 65535);
    default = null;
    example = 7778;
    description = ''
      cc-pages (cc-page のページを見せるローカル web ビューア。home/modules/cc-pages.nix) が
      待ち受ける port。bind 先は 127.0.0.1 のまま変えない (LAN には出さない)。

      null (既定) なら何も置かず、cc-pages の既定の 7777 で待ち受ける。7777 が
      ほかと衝突するマシンだけ、そのホストの modules (dotfiles-private に登録した
      ファイルか、ローカル flake の tmp) で選ぶ。

      値を入れると home-manager が ~/.config/cc-pages/config.toml に
      `addr = "127.0.0.1:<port>"` を書く。daemon (`cc-pages serve`) も、skill が
      ページを作る `cc-pages new` (返すリンク) も、このファイルを読む。systemd の unit の
      環境変数 (CC_PAGES_ADDR) で渡さないのは、new に届かずリンクが 7777 のまま残るため。

      - 反映は home-manager switch (~/dotfiles/setup --update でもよい)。port が変わると
        switch が cc-pages.service を再起動する
      - config.toml を home-manager が持つので、手で書いた config.toml があると switch が
        「既にファイルがある」で止まる。退けてから switch する
      - port を変える前に作ったページのリンク (http://localhost:<前の port>/…) は開けなくなる。
        ページそのものは残るので、リンクの port を今の値に書き換えれば開ける
      - Claude Code の footer の cc-page のバッジ (home/modules/claude.nix が作る
        ~/.local/state/dotfiles/claude-footer-links.json) も、この port のページだけを拾う。
        settings.json へ写すのは scripts/bootstrap-claude-footer-links.sh (setup --update で走る)
      - status line の先頭の 📄top (cc-pages の会話のトップページへのリンク。~/.claude/statusline-command.sh) も、
        この port の /s/<session_id>/ を指す (home/modules/claude.nix が埋める。switch で変わる)
    '';
  };

  options.dotfiles.ntn.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.group == "all";
    defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
    example = false;
    description = ''
      ntn (Notion の CLI。nix/pkgs/ntn) を入れるか。既定はグループで決まる (all なら on、minimum なら off)。

      true のとき home.packages に ntn を入れ、`~/.local/state/dotfiles/ntn.json` (`ntn.keyring`) を置く。false ならどちらも置かず、
      setup は bootstrap-ntn・bootstrap-path-shadow を飛ばす。Windows の ntn は `wsl.windowsFiles.ntn.enable`。
    '';
  };

  options.dotfiles.ntn.keyring = lib.mkOption {
    type = lib.types.nullOr lib.types.bool;
    default = null;
    example = false;
    description = ''
      ntn (Notion CLI) が `ntn login` の token を OS の keychain に置くか (ntn の config.json の `keyring`)。
      keychain の無い・続かないマシン (SSH で入る Linux の VM など) では `ntn login` が keychain のエラーで
      落ちるので、false にして token を ntn の config directory の `auth.json` に置く。

      - null (既定): config.json に触らない (false から null に戻しても、書いた keyring は残る。
        keychain に戻すなら true)
      - false: config.json に `"keyring": false` を書く (token は config directory の `auth.json`。
        config directory を 700・`auth.json` を 600 にもそろえる)
      - true: config.json に `"keyring": true` を書く (OS の keychain に戻すとき)

      config.json は ntn が自分で書き換える (`ntn login` が既定の workspace を書く) ので、Nix では置かない
      (store の読み取り専用の symlink にすると ntn が書けずに落ちる)。値は `~/.local/state/dotfiles/ntn.json`
      (home/modules/ntn.nix) に落ち、nix/scripts/bootstrap-ntn.sh が `~/dotfiles/setup --update` のたびに
      config.json の `keyring` だけを merge する (無ければ ntn が作るのと同じ形で作る)。反映は
      `~/dotfiles/setup --update` で、`home-manager switch` だけでは config.json に届かない。
      ntn では環境変数 `NOTION_KEYRING` が config.json より強いが、dotfiles はそれを入れない。

      使うマシンのホストの modules (dotfiles-private に登録したファイルか、ローカル flake の tmp。mkHome の
      引数ではない) に書く。書き方は nix/README.md の「ntn (Notion CLI) の token をファイルに置く (keyring)」。
    '';
  };

  options.dotfiles.codex.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.group == "all";
    defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
    example = true;
    description = ''
      Codex CLI (OpenAI のコーディング エージェントの CLI。nixpkgs の `codex`) を入れるか。既定はグループで決まる (all なら on、minimum なら
      off)。minimum のホストで入れるなら true を書く。

      true のとき home.packages に nixpkgs の codex を入れる (版は nixpkgs の pin に従う。`codex` の自己更新では上がらない)。設定とログイン
      (`~/.codex`) は dotfiles では扱わない (codex を起こして手でログインする)。Windows の Codex CLI は `wsl.windowsFiles.codex.enable`
      (Windows の runner のホストの値では `[tools] windowsCodex`)。
    '';
  };

  options.dotfiles.agy.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.group == "all";
    defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
    example = true;
    description = ''
      Antigravity (`agy`) 一式を入れるか。既定はグループで決まる (all なら on、minimum なら off)。minimum のホストで入れるなら、そのホストの
      modules (dotfiles-private の `nix/hosts/<ホスト>.nix` か、ローカル flake の tmp) で true を書く。

      true のとき入るもの: `~/.gemini/AGENTS.md`・`~/.gemini/config/skills/` の公開 skill・guard script と adapter・status line の script・
      git の環境変数だけを `agy` に渡す wrapper `agy-git` (home/modules/agy.nix)、fish・bash の abbr / alias の `a`。setup の手順では、
      mise の `agy` (`aqua:google-antigravity/antigravity-cli`。bootstrap-mise.sh) と `bootstrap-agy-*` (private な skill と rules の変換・
      `~/.gemini/config/hooks.json` の登録・`~/.gemini/antigravity-cli/settings.json` の statusLine)。

      `claude.enable = false` のホストでも単独で動く。false ならどれも入れず、setup は `bootstrap-agy-*` を飛ばして mise の agy を入れない
      (前に入れたものは消さない)。Windows の Antigravity (`agy`) は `wsl.windowsFiles.agy.enable` (Windows の runner のホストの値では
      `[tools] windowsAgy`)。
    '';
  };

  options.dotfiles.herdr = {
    # やめた (旧 herdr の TUI。上の retiredSwitch)
    enable = retiredSwitch "旧 herdr の TUI";

    hub.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all";
      defaultText = lib.literalExpression ''config.dotfiles.group == "all"'';
      example = false;
      description = ''
        集約ハブ (表の herdrHub) を使うか。既定はグループで決まる (all なら on、minimum なら off)。

        読むのは Windows の runner だけ (ホストの値の `[tools] herdrHub` と、表から書き出した groups.json の既定。herdr-app のハブ
        `%USERPROFILE%\h` を作り、mod pjp-spaces と土台の skill を置く)。Linux の setup と home-manager は読まず、何もしない
        (前は setup が旧 herdr のハブ `~/h` を hub-init.sh で作っていた。旧 herdr をやめて外した。作った `~/h` は消さない)。
        表から外さないのは、同じ key を Windows の runner が読むため。
      '';
    };
  };

  options.dotfiles.herdrCore.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.group == "all" && pkgs.stdenv.hostPlatform.isLinux;
    defaultText = lib.literalExpression ''config.dotfiles.group == "all" && pkgs.stdenv.hostPlatform.isLinux'';
    example = false;
    description = ''
      herdr-core (hc) を入れるか (home/modules/herdr-core.nix)。Linux のホストだけで、既定はグループで決まる (all なら Linux で on、minimum なら off)。

      herdr-app (Windows・macOS の desktop app) が SSH でつなぐ machine は、その machine の herdr-core が terminal を
      持つので、server になりうる Linux のホストには herdr-core が要る。版は Windows の herdr-core と同じ
      (nix/pkgs/herdr-core/releases.json) で、同じ版ならつなぐときに写し直しを聞かれない。

      `herdr-core` と `hc` を home.packages に入れ、`~/.local/bin/herdr-core`・`~/.local/bin/hc` も同じ binary への
      リンクにする (remote の herdr-core の探し先の 2 つ目。非対話の SSH の PATH に nix の profile が入らないホストのため)。
      前に `hc machine add --install` などで写した `~/.local/bin/herdr-core`・`hc` は、リンクに置き換わる。
      store の core は `hc update` が「nix のもの」として断る。このホストへは `hc machine update` を打たず、版は
      releases.json を上げる PR で上げる (nix/README.md の「herdr-core (hc) を Nix で入れる」)。
      systemd の linger (`linger.enable`) の既定もこの値に従う (ログアウトしても server を止めない)。

      minimum のホストで入れるなら、そのホストの modules (dotfiles-private に登録したファイルか、ローカル flake の tmp) で true にする
      (all のホストで外すなら false)。
    '';
  };

  options.dotfiles.linger.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.herdrCore.enable;
    defaultText = lib.literalExpression "config.dotfiles.herdrCore.enable";
    example = false;
    description = ''
      systemd の linger (ユーザーの user manager を、ログインしていない間も動かしておく) を setup が有効にするか
      (dotfiles-private の docs/adr/101_linger_with_herdr_core_*)。既定は herdr-core と同じ (`herdrCore.enable`)。グループからは on にならず、
      ホストが herdrCore を足せば付いてくる (dotfiles-private の ADR 109)。

      herdr-core の server は user の service (`hc-serve-<id>.service`) として user manager (`user@<uid>.service`) の中で動く。linger が
      無いと、最後の login session が消えてから logind の `UserStopDelaySec` (既定 10 秒) で user manager ごと止まり、server と agent も
      止まる (herdr-app は machine add のときに「Agents on <ホスト> stop when you disconnect」と警告する)。ほかの user の service
      (cc-pages・Dev Tracker の見回り役・T3 Code) も、同じわけで止まらなくなる。

      true のとき、setup の手順 `linger` (「既存マシン更新」(`--update`) にも入る) が、Linger が yes でなければ
      `sudo loginctl enable-linger <ユーザー>` を打つ (sudo を呼ぶのはそのときだけ)。sudo がパスワードを訊けなければ飛ばし、最後の
      「残りの手作業」が知らせる。NixOS では loginctl を打たず、nixos-config の `users.users.<名前>.linger = true;` を案内する。
      systemd の動いていないホスト (systemd の無い WSL・macOS) では何もしない。

      false のホストでは何もしない (有効にした linger を外さない。外すなら `sudo loginctl disable-linger <ユーザー>` を手で打つ)。
      要らないホストは、そのホストの modules (dotfiles-private に登録したファイルか、ローカル flake の tmp) で false にする。
      書き方は nix/README.md の「ログアウトしても止めない (linger)」。
    '';
  };

  options.dotfiles.osCaBundle = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      example = false;
      description = ''
        自前の証明書の束を持つツール (nixpkgs の python の certifi・uv・venv の requests・gcloud) にも
        OS の信頼ストア (/etc/ssl/certs/ca-certificates.crt) を読ませる環境変数 (NIX_SSL_CERT_FILE・
        SSL_CERT_FILE・REQUESTS_CA_BUNDLE・CLOUDSDK_CORE_CUSTOM_CA_CERTS_FILE) を、session に入れるか
        (home/modules/os-ca-bundle.nix。ADR 028)。入るのは Linux のホストで束があるときだけ (macOS では
        何もしない)。minimum の道具 (どのグループでも既定で on)。

        false にすると 4 つとも入れない。入れたくないホストだけ、そのホストの modules
        (dotfiles-private に登録したファイルか、ローカル flake の tmp) で false にする。

        反映は `~/dotfiles/setup --update` のあと、新しい login から開いた shell から (反映の前から
        続いている process の下の shell には入らない。nix/README.md の「証明書の束を OS の信頼ストアに寄せる」)。
      '';
    };

    requestsCaBundle.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      example = false;
      description = ''
        `enable = true` のとき、REQUESTS_CA_BUNDLE も入れるか。false にすると、残りの 3 つ
        (NIX_SSL_CERT_FILE・SSL_CERT_FILE・CLOUDSDK_CORE_CUSTOM_CA_CERTS_FILE) だけを入れる。
        `enable = false` なら意味を持たない (4 つとも入れない)。

        requests は REQUESTS_CA_BUNDLE を、アプリが Session に置いた verify (私設 CA の束・False) より
        先に使う。Session の verify で自己署名の機器などに繋ぐ script をよく動かすホストは false にする
        (コマンド 1 回だけなら `REQUESTS_CA_BUNDLE= <コマンド>` と空で打てば足りる)。false にすると、
        venv に入れた PyPI の requests は certifi の束を読むまま残る。
      '';
    };
  };

  options.dotfiles.wsl = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        WSL 上で動作しているか。WSL 固有の分岐に使う。

        mkHome の引数で `wsl.enable = true;` のように指定する (dotfiles-private に
        登録したファイルか、ローカル flake の tmp)。
      '';
    };

    windowsUserName = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "alice";
      description = ''
        ホスト側 Windows のユーザー名。`/mnt/c/Users/<名前>/...` の組み立てに使う。
        `wsl.enable = true` のときだけ意味を持つ。

        使うところは 2 つ:

        - `windowsFiles.enable` の配り先 (`/mnt/c/Users/<名前>`)。未設定なら評価時に止まる
        - `onePassword.windowsUserName` の既定値 (1Password の op-ssh-sign のパス)

        Linux 側のユーザー名 (home.username) とは別物なので、マシンごとに
        mkHome の引数で指定する (dotfiles-private に登録したファイルか、ローカル flake の
        tmp)。値は WSL 上で次を実行すると判る:

            pwsh.exe -NoProfile -Command '$env:USERNAME'

        Nix の評価は純粋なのでこのコマンドを評価時に実行して自動取得すること
        はできない (getEnv や --impure は nix flake check を壊す)。
      '';
    };

    windowsFiles.enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      example = true;
      description = ''
        repo 直下の `win/` を Windows 側 (`/mnt/c/Users/<windowsUserName>`) へ配るマシンか。
        `wsl.enable = true` と `windowsUserName` が要る (欠けていれば評価時に止まる)。

        switch は Windows 側に触らない。home-manager は配り先を
        `~/.local/state/dotfiles/windows-files.json` に置き、Google 日本語入力の設定を
        組み立てる `pjp-google-ime` を PATH に入れるだけで (home/modules/windows-files.nix)、
        `win/` を読んで /mnt/c へコピーするのは nix/scripts/bootstrap-windows-files.sh、
        Google 日本語入力の設定を組み立てて置くのは nix/scripts/bootstrap-windows-google-ime.sh
        (dotfiles-private の docs/adr/015_win_google_ime_powertoys_*)。`~/dotfiles/setup --update`
        (bootstrap まで走る) で揃う。

        `win/` を home-manager で読まないのは、ローカル flake が本体を
        `path:<repo>/nix` で読むので、その評価から repo 直下が見えないため
        (dotfiles-private の docs/adr/010_win_files_from_wsl_*)。
      '';
    };

    windowsFiles.typeClipboard.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に type-clipboard (クリップボードの文字を選んだ窓へキー入力として打ち込む自作のアプリ。
        pollenjp/type-clipboard の GitHub の Release の exe) を入れるマシンか。`windowsFiles.enable = true` の
        マシンでだけ使える (false のマシンで true にすると評価時に止まる)。既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        switch は Windows 側に触らない。値は `~/.local/state/dotfiles/windows-files.json` の `typeClipboard` に
        落ち、`~/dotfiles/setup --update` で走る nix/scripts/bootstrap-windows-type-clipboard.sh が読む。
        true のマシンでは、配った `Install-TypeClipboard.ps1` (win/type-clipboard/) で、固定した版の exe を
        Release から落とし、SHA-256 が合えば `%LOCALAPPDATA%\Programs\type-clipboard` に置いてスタートメニューに
        出す (入っていなければ入れ、版がずれていれば ⚠ で知らせるだけ)。版と SHA-256 は ps1 で固定する
        (win/README.md の「type-clipboard」)。

        false に戻しても、入れたものは消さない (setup が見なくなるだけ。消し方は win/README.md)。
      '';
    };

    windowsFiles.ntn.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = false;
      description = ''
        Windows に ntn (Notion の CLI。winget の `Notion.ntn`) を、dotfiles が固定した版で入れるマシンか。
        効くのは `windowsFiles.enable = true` のマシンだけ。既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。

        switch は Windows 側に触らない。値は `~/.local/state/dotfiles/windows-files.json` の `ntn` に落ち、
        `~/dotfiles/setup --update` で走る nix/scripts/bootstrap-windows-ntn.sh が読む。true のマシンでは、配った
        `Install-Ntn.ps1` (win/ntn/) が、入っていなければ入れ、版がずれていれば固定した版に揃えて winget の pin を足す
        (ntn.exe が動いていれば揃えずに ⚠ で知らせる)。版は ps1 の `-Version` の既定値で固定する (win/README.md の「ntn」)。

        false に戻しても、入れたものは消さない (setup が見なくなるだけ。消し方は win/README.md)。
      '';
    };

    windowsFiles.claudeCode.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = false;
      description = ''
        Windows に Claude Code (winget の `Anthropic.ClaudeCode`) を、dotfiles が固定した版で入れるマシンか。
        効くのは `windowsFiles.enable = true` のマシンだけ。WSL の claude (mise が入れる。`claude.enable`) とは別のもの。
        既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。

        switch は Windows 側に触らない。値は `~/.local/state/dotfiles/windows-files.json` の `claudeCode` に落ち、
        `~/dotfiles/setup --update` で走る nix/scripts/bootstrap-windows-claude-code.sh が読む。true のマシンでは、配った
        `Install-ClaudeCode.ps1` (win/claude-code/) が、入っていなければ入れ、版がずれていれば固定した版に揃えて winget の pin を
        足す (Windows の Claude Code が動いていれば揃えずに ⚠ で知らせる)。版は ps1 の `-Version` の既定値で固定し、
        `CLAUDE_CODE_PACKAGE_MANAGER_AUTO_UPDATE` は設定しない (win/README.md の「Claude Code」)。Claude Code の設定
        (`%USERPROFILE%\.claude`) とログインには触らない。

        false に戻しても、入れたものは消さない (setup が見なくなるだけ。消し方は win/README.md)。
      '';
    };

    windowsFiles.claudeAccounts.enable = lib.mkOption {
      type = lib.types.bool;
      default =
        config.dotfiles.group == "all"
        && config.dotfiles.wsl.windowsFiles.enable
        && config.dotfiles.wsl.windowsFiles.claudeCode.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable && config.dotfiles.wsl.windowsFiles.claudeCode.enable'';
      example = false;
      description = ''
        Windows の claude-personal・claude-work (ログインだけを分けて Windows の Claude Code を起こすコマンド。Linux の
        `claude-<名前>` と同じ考え) を、Windows の runner が用意するマシンか。runner の手順 `claude-accounts` が
        `%USERPROFILE%\.claude-<名前>` と `claude-<名前>.exe` を置き、その置き場をユーザーの PATH に足す (win/README.md の
        「claude-personal・claude-work」)。効くのは Windows の Claude Code を入れるマシン (`windowsFiles.claudeCode.enable`) だけ。

        settings.json と CLAUDE.md をファイルの symlink で `~/.claude` と共有するので、初回の apply で UAC の確認が 1 回出る。
        既定はグループで決まる (all なら、win/ を配り Windows の Claude Code を入れるマシンで on。minimum なら off で、使うホストが
        true を書く)。

        WSL の setup はこの switch を読まない (Windows にしか無い手順)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsClaudeAccounts` と、Windows の runner が読むグループの既定 (win/runner/groups.json) に落ちる。Windows の runner
        では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の `[tools]` に `windowsClaudeAccounts = true` (か false) を書く。

        false に戻しても、作った `~/.claude-<名前>` とコマンドは消さない (runner が見なくなるだけ。片付け方は win/README.md)。
      '';
    };

    windowsFiles.claudeDesktop.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = false;
      description = ''
        Windows に Claude Desktop (Claude のデスクトップ版。winget の `Anthropic.Claude` の MSIX) を、dotfiles が固定した版で入れるマシンか。
        Cowork (VM の中で動くエージェント) は MSIX でしか動かないので、winget に `--installer-type msix` で名指しし、管理者の権限で入れる
        (Cowork の常駐 `CoworkVMService` は管理者の権限で入れたときだけ登録される)。そのため入れるときに UAC の確認が 1 回出る。
        既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        読むのは Windows の runner だけ (手順 `claude-desktop`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsClaudeDesktop` と、Windows の runner が読むグループの既定 (win/runner/groups.json) に落ちる。Windows の runner では、
        ホストの値 (dotfiles-private の `win/hosts/*.toml`) の `[tools]` に `windowsClaudeDesktop = true` (か false) を書く。入れるのは入って
        いないときだけで、入れた後の更新は Claude Desktop の自動更新に任せる (win/README.md の「Claude Desktop」)。

        false に戻しても、入れたものは消さない (runner が見なくなるだけ)。
      '';
    };

    windowsFiles.herdr.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = false;
      description = ''
        Windows に herdr-app と herdr-core (hc) を、dotfiles が固定した版で入れるマシンか (herdr-app の mod・キー・skill の手順の on/off も兼ねる)。
        効くのは `windowsFiles.enable = true` のマシンだけ (配らないマシンでは true でも何もしない)。既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。
        WSL の旧 herdr の TUI (やめた `herdr.enable`) とは別のもの。前は Windows の herdr の TUI (winget の `Herdr.Herdr`) も入れていたが、
        やめた (Windows の PC から外す手順は win/README.md の「herdr の TUI をやめた」)。名前は前のまま。

        switch は Windows 側に触らない。値は `~/.local/state/dotfiles/group.json` の `tools.windowsHerdr` に落ち (home/modules/group.nix。
        `windows-files.json` には入れない)、`~/dotfiles/setup --update` は false なら
        bootstrap-windows-herdr-app.sh を飛ばす (script の冒頭の `# tool: windowsHerdr`)。bootstrap-windows-pin-updates.sh も、false なら
        herdr-app・herdr-core の新しい版を確かめない。group.json が無い前の世代では、今までどおり入れる。

        false に戻しても、入れたものは消さない (setup が見なくなるだけ。消し方は win/README.md)。
      '';
    };

    windowsFiles.openssh.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows の OpenSSH を、dotfiles が固定した版 (winget の `Microsoft.OpenSSH.Preview`。`C:\Program Files\OpenSSH` に入る MSI) に
        入れ替えるマシンか。効くのは `windowsFiles.enable = true` のマシンだけ (配らないマシンでは true でも何もしない)。Windows には
        OpenSSH (`C:\Windows\System32\OpenSSH`。Windows の機能) が初めから入っていて、WSL の ssh の wrapper も git も、固定した版が無ければ
        それを使う。版を上げるのは minimum の役目にしない (入れるときに UAC の確認が出て、Windows Installer の不調な PC では落ちる)。
        既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        switch は Windows 側に触らない。値は `~/.local/state/dotfiles/group.json` の `tools.windowsOpenssh` に落ち
        (home/modules/group.nix。`windows-files.json` には入れない)、`~/dotfiles/setup --update` は false なら
        bootstrap-windows-openssh.sh を飛ばす (script の冒頭の `# tool: windowsOpenssh`。group.json やその欄が無い前の世代では、今までどおり
        流す)。true のマシンでは、配った `Install-OpenSSH.ps1` (win/openssh/) が、入っていなければ固定した版を入れ (UAC の確認が出る)、
        ずれていれば ⚠ で知らせる (揃えはしない。win/README.md の「OpenSSH」)。bootstrap-windows-pin-updates.sh も、false なら OpenSSH の
        新しい版を確かめない (欄が無い前の世代は確かめる)。sshd (`windowsFiles.sshd.enable`) は固定した版の MSI に Server を足すので、sshd を
        入れるホストでは true にする。

        Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の `[tools]` に `windowsOpenssh = true` を書く。

        false に戻しても、入れたものは消さない (setup が見なくなるだけ。外し方は win/README.md の「OpenSSH」)。
      '';
    };

    windowsFiles.tailscale.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に Tailscale (winget の `Tailscale.Tailscale`。machine スコープの MSI) を、dotfiles が固定した版で入れるマシンか。
        効くのは `windowsFiles.enable = true` のマシンだけ (配らないマシンでは true でも何もしない)。tailnet にログインして使う
        VPN の道具。既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        switch は Windows 側に触らない。値は `~/.local/state/dotfiles/group.json` の `tools.windowsTailscale` に落ち
        (home/modules/group.nix。`windows-files.json` には入れない)、`~/dotfiles/setup --update` は false なら
        bootstrap-windows-tailscale.sh を飛ばす (script の冒頭の `# tool: windowsTailscale`。group.json やその欄が無い前の世代でも、
        script が入れないマシンとして飛ばす)。true のマシンでは、配った `Install-Tailscale.ps1` (win/tailscale/) が、入っていなければ
        固定した版を入れて winget の pin を足す (UAC の確認が出る)。入っていれば上げない (Tailscale が自分で上がる。入っている版の方が
        新しくても下げない)。版は ps1 の `-Version` の既定値で固定する (win/README.md の「Tailscale」)。bootstrap-windows-pin-updates.sh も、
        true のときだけ Tailscale の新しい版を確かめる。tailnet へのログインには触らない (入れた後に手でする)。

        Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の `[tools]` に `windowsTailscale = true` を書く。

        false に戻しても、入れたものは消さない (setup が見なくなるだけ。消し方は win/README.md)。
      '';
    };

    windowsFiles.sshd.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に sshd (OpenSSH Server) を入れ、Tailscale (tailnet) と localhost からだけ、鍵でだけ SSH で入れるようにするマシンか。
        iPhone の Herdr のアプリや hc が、Windows の herdr-core に SSH でつなぐのに使う。効くのは `windowsFiles.enable = true` の
        マシンだけ (配らないマシンでは true でも何もしない)。PC に外から入る口を開ける。既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら
        true を書く。入る経路の Tailscale も入れるホスト (`windowsFiles.tailscale.enable`) で使う。

        switch は Windows 側に触らない。値は `~/.local/state/dotfiles/group.json` の `tools.windowsSshd` に落ち (home/modules/group.nix)、
        `~/dotfiles/setup --update` は false なら bootstrap-windows-sshd.sh を飛ばす (script の冒頭の `# tool: windowsSshd`)。true の
        マシンでは、配った `Install-Sshd.ps1` (win/openssh/) が、dotfiles が winget で固定した OpenSSH (`Install-OpenSSH.ps1` が入れる
        `C:\Program Files\OpenSSH`) に server を足して入れ、sshd の設定 (鍵だけ・AllowUsers と Match Address で tailnet と localhost に限る)・Windows Firewall の
        拒否の規則・自動起動を揃える (入っていないときだけ setup が入れる。UAC の確認が出る。ずれていれば ⚠ で知らせ、揃えはしない)。
        Windows の機能 (System32) の OpenSSH Server とは二重にしない (win/README.md の「sshd」)。

        Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の `[tools]` に `windowsSshd = true` を書く。

        false に戻しても、入れたものは消さない (setup が見なくなるだけ。止め方・消し方は win/README.md)。
      '';
    };

    windowsFiles.sshd.authorizedKeys = lib.mkOption {
      type = lib.types.nullOr (lib.types.listOf lib.types.str);
      default = null;
      example = lib.literalExpression ''
        [ "from=\"100.64.0.1,fd7a:115c:a1e0::1\" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI... phone (Herdr)" ]
      '';
      description = ''
        `windowsFiles.sshd.enable` の sshd に入れる公開鍵。authorized_keys の 1 行を 1 つの文字列で書く (先頭に `from="<端末の
        Tailscale の IP>"` を付けると、鍵が漏れてもその端末からしか使えない)。Windows のユーザーは管理者なので、sshd は
        `C:\ProgramData\ssh\administrators_authorized_keys` を読む。

        null (既定) なら dotfiles は鍵を置かない (そのファイルが無ければ空で作り、権限だけ揃える。中身は手で置く)。list なら、
        bootstrap-windows-sshd.sh が Windows の `%LOCALAPPDATA%\dotfiles\sshd\authorized_keys` へ写しを置き、`Install-Sshd.ps1` が
        その写しどおりに administrators_authorized_keys を書く (写しに無い鍵は消す。空の list なら鍵は 0 本で、誰も入れない)。
        値は `~/.local/state/dotfiles/windows-sshd.json` の `authorizedKeys` に落ちる (home/modules/windows-files.nix)。

        公開鍵と、from= に書く端末の IP は public な dotfiles には書かず、dotfiles-private のホストの値に書く (端末の足し引きが PR に
        残る)。1 行に改行は入れられない (評価で止まる)。
      '';
    };

    windowsFiles.t3Code.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に T3 Code (winget の `T3Tools.T3Code`。user スコープ) を dotfiles が固定した版で入れ、テレメトリを切るユーザー環境変数
        (`T3CODE_TELEMETRY_ENABLED=false`) と、`%USERPROFILE%\.t3\userdata\settings.json` の決めたキー (Claude の home・新しいスレッドの
        既定) を合わせるマシンか。既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        読むのは Windows の runner だけ (手順 `t3-code` と `t3-code-settings`。WSL の setup に同じ手順は無い)。値は
        `~/.local/state/dotfiles/group.json` の `tools.windowsT3Code` に落ちるが、WSL の setup は使わない。Windows の runner では、
        ホストの値 (dotfiles-private の `win/hosts/*.toml`) の `[tools]` に `windowsT3Code = true` を書く。Claude に
        `CLAUDE_CODE_ENTRYPOINT=""` を渡すかはホストの値の `[t3Code] clearClaudeEntrypoint` (win/README.md の「T3 Code」)。

        false に戻しても、入れたものと書いた設定は消さない (runner が見なくなるだけ)。
      '';
    };

    windowsFiles.codex.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に Codex CLI (OpenAI のコーディング エージェントの CLI。winget の `OpenAI.Codex` の portable) を dotfiles が固定した版で入れ、
        `codex` と打てる形 (winget が置く `%LOCALAPPDATA%\Microsoft\WinGet\Links\codex.exe` の symlink か、置き場所の `codex.exe` の hardlink) を揃えるマシンか。既定はグループで決まる (all なら
        win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        読むのは Windows の runner だけ (手順 `codex`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsCodex` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の
        `[tools]` に `windowsCodex = true` を書く。winget は昇格せずに打つ (UAC の確認は出ない。win/README.md の「Codex CLI」)。

        false に戻しても、入れたものは消さない (runner が見なくなるだけ。消し方は win/README.md)。
      '';
    };

    windowsFiles.agy.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に Antigravity (`agy`。winget の `Google.AntigravityCLI` の portable) を dotfiles が固定した版で入れ、
        `%USERPROFILE%\.gemini\` の設定一式 (`AGENTS.md`・skills・rules・`hooks.json`・`keybindings.json`・`settings.json` の statusLine) と
        `agy-git.exe` を置くマシンか。既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで
        入れるなら true を書く。

        読むのは Windows の runner だけ (手順 `agy`・`agy-browser`・`agy-files`・`agy-skills`・`agy-hooks`・`agy-keybindings`・`agy-settings`・`agy-hc-skill`・
        `agy-herdr-app-skill`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の `tools.windowsAgy` に落ちる。
        Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の `[tools]` に `windowsAgy = true` を書く
        (`/browser` の依存として `windowsNodejs` と `windowsChrome` が要る。minimum のホストでは、その 2 つも `true` で書く)。
        `agy` は自己更新で上がるため、runner は入っていないときだけ入れ、入っている版の方が新しくても下げない (win/README.md の「Antigravity (agy)」)。

        false に戻しても、入れたものと設定は消さない (runner が見なくなるだけ)。
      '';
    };

    windowsFiles.everything.enable = wingetAppOption {
      key = "windowsEverything";
      name = "Everything (ファイル名の検索)";
      package = "voidtools.Everything";
      step = "everything";
      install = "machine スコープのインストーラーなので、入れるときに UAC の確認が出る";
    };

    windowsFiles.sevenZip.enable = wingetAppOption {
      key = "windowsSevenZip";
      name = "7-Zip";
      package = "7zip.7zip";
      step = "7zip";
      install = "machine スコープのインストーラーなので、入れるときに UAC の確認が出る";
    };

    windowsFiles.notionApp.enable = wingetAppOption {
      key = "windowsNotionApp";
      name = "Notion のデスクトップ版";
      package = "Notion.Notion";
      step = "notion-app";
      install = "user スコープなので UAC の確認は出ない。サインインは手でする";
    };

    windowsFiles.discord.enable = wingetAppOption {
      key = "windowsDiscord";
      name = "Discord";
      package = "Discord.Discord";
      step = "discord";
      install = "user スコープなので UAC の確認は出ない。サインインは手でする";
    };

    windowsFiles.obsStudio.enable = wingetAppOption {
      key = "windowsObsStudio";
      name = "OBS Studio";
      package = "OBSProject.OBSStudio";
      step = "obs-studio";
      install = "machine スコープのインストーラーなので、入れるときに UAC の確認が出る";
    };

    windowsFiles.slack.enable = wingetAppOption {
      key = "windowsSlack";
      name = "Slack";
      package = "SlackTechnologies.Slack";
      step = "slack";
      install = "user スコープなので UAC の確認は出ない。サインインは手でする";
    };

    windowsFiles.screenToGif.enable = wingetAppOption {
      key = "windowsScreenToGif";
      name = "ScreenToGif";
      package = "NickeManarin.ScreenToGif";
      step = "screentogif";
      install = "winget が machine スコープの MSI を選ぶと、入れるときに UAC の確認が出る";
    };

    windowsFiles.voicemeeter.enable = wingetAppOption {
      key = "windowsVoicemeeter";
      name = "Voicemeeter Banana (仮想の音声のミキサー)";
      package = "VB-Audio.Voicemeeter.Banana";
      step = "voicemeeter";
      install = "machine スコープのインストーラーで、入れるときに UAC の確認が出る。仮想の音声の機器 (ドライバー) を入れるので、使えるのは Windows を再起動した後 (runner は再起動しない)";
    };

    windowsFiles.nodejs.enable = wingetAppOption {
      key = "windowsNodejs";
      name = "Node.js (LTS)";
      package = "OpenJS.NodeJS.LTS";
      step = "nodejs";
      install = "machine スコープのインストーラーなので、入れるときに UAC の確認が出る。PATH で `npx` が引ければ winget 以外で入れたものも入っているとみる (`-Command npx`)。Antigravity (`windowsAgy`) の `/browser` 機能が `npx` 経由で Chrome DevTools MCP を起動するために依存する";
    };

    windowsFiles.power.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows の電源 (電源につないだときの、画面を消すまで・スリープするまで・休止状態にするまでの時間) とスクリーンセーバーを、
        runner のホストの値の `[power]` (`monitorOffMinutes`・`sleepMinutes`・`hibernateMinutes`・`screenSaver`。書かなければ 120 分・300 分・
        しない・なし) に揃えるマシンか。`powercfg /change` (今の電源プランの AC の値) と HKCU のスクリーンセーバーの値を書く。管理者の権限は要らない
        (win/README.md の「電源とスクリーンセーバー」)。

        false に戻しても、書いた値は戻さない (runner が見なくなるだけ)。

        読むのは Windows の runner だけ (手順 `power`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsPower` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の
        `[tools]` に `windowsPower = true` を書く (all のホストで使わないなら false)。既定はグループで決まる (all なら win/ を配るマシンで on、
        minimum なら off)。
      '';
    };

    windowsFiles.googleImeOnly.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows のこのユーザーの言語の一覧の日本語の入力方式 (InputMethodTips) を Google 日本語入力だけにする (Microsoft IME を外す) マシンか。
        Google 日本語入力が入っていなければ外さない (日本語を打てなくなるため)。`Set-WinUserLanguageList` で書く (win/README.md の
        「Microsoft IME を外す」)。

        false に戻しても、外した入力方式は足し直さない (Windows の「設定」→「時刻と言語」→「言語と地域」で足す)。

        読むのは Windows の runner だけ (手順 `google-ime-only`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsGoogleImeOnly` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の
        `[tools]` に `windowsGoogleImeOnly = true` を書く (all のホストで使わないなら false)。既定はグループで決まる (all なら win/ を配るマシンで on、
        minimum なら off)。
      '';
    };

    windowsFiles.utf8Locale.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows の既定の文字コード (システム ロケールの ACP・OEMCP・MACCP。「ベータ: ワールドワイド言語サポートで Unicode UTF-8 を使用」と同じ) を
        UTF-8 (65001) にするマシンか。HKLM を書くので、揃えるときに UAC の確認が 1 回出る。効くのは Windows を再起動した後 (runner は再起動しない)。
        前の値は `%LOCALAPPDATA%\dotfiles\state\utf8-locale.previous.json` に残す (win/README.md の「UTF-8 の既定の文字コード」に戻し方)。

        false に戻しても、書いた値は戻さない (runner が見なくなるだけ。戻し方は win/README.md)。

        読むのは Windows の runner だけ (手順 `utf8-locale`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsUtf8Locale` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の
        `[tools]` に `windowsUtf8Locale = true` を書く (all のホストで使わないなら false)。既定はグループで決まる (all なら win/ を配るマシンで on、
        minimum なら off)。
      '';
    };

    windowsFiles.oneDriveRemoval.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows の OneDrive を外す (winget の `Microsoft.OneDrive` を uninstall する) マシンか。OneDrive にアカウントをリンクしている・
        フォルダーのバックアップ (デスクトップ・ドキュメント・画像を OneDrive へ移す) を使っているときは、ファイルを失わないよう外さずに
        知らせる (リンクの解除は OneDrive の画面の手作業。win/README.md の「OneDrive を外す」)。

        false に戻しても、外したものは入れ直さない (runner が見なくなるだけ)。

        読むのは Windows の runner だけ (手順 `onedrive-removal`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsOneDriveRemoval` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の
        `[tools]` に `windowsOneDriveRemoval = true` を書く (all のホストで使わないなら false)。既定はグループで決まる (all なら win/ を配るマシンで on、
        minimum なら off)。
      '';
    };

    windowsFiles.wsl.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に WSL と distro を入れるマシンか。distro は runner のホストの値の `[wsl]` (`distribution`・`name`。書かなければ
        `Ubuntu-24.04` を `u24` の名前で) で、その名前の distro が無いときだけ `wsl --install --distribution <distro> --name <名前> --no-launch` で
        入れる。WSL そのもの (Virtual Machine Platform) が無ければ、先に `wsl --install --no-distribution` を UAC で昇格させて入れる (確認が 1 回
        出る)。効くのは Windows を再起動した後で、runner は再起動しない (再起動の後の apply で distro を入れる)。distro の初めてのユーザーを作るのは
        対話なので手作業 (`wsl -d <名前>` を開く。win/README.md の「WSL」)。

        読むのは Windows の runner だけ (手順 `wsl`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsWsl` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の
        `[tools]` に `windowsWsl = true` を書く (all のホストで使わないなら false)。既定はグループで決まる (all なら win/ を配るマシンで on、
        minimum なら off)。

        false に戻しても、入れたものは消さない (runner が見なくなるだけ)。
      '';
    };

    windowsFiles.privacy.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows のプライバシーの設定 (新しい PC のセットアップ (OOBE) の「デバイスのプライバシー設定の選択」で選ぶもの) を、共有しない側に
        揃えるマシンか。このユーザーの値 (手書き入力とタイピングの改善・エクスペリエンスのカスタマイズ・広告 ID・オンライン音声認識。HKCU) は
        手順 `privacy-user` が、PC 全体の値 (位置情報サービス・デバイスの検索・診断データを必須だけに。HKLM) は手順 `privacy-machine` が書く
        (PC 全体の値は UAC の確認が 1 回出る)。書くのは Windows の「設定」のトグルが書く値で、組織の管理 (グループ ポリシー・MDM) の値は書かない
        (共有する側に決まっていれば、書かずに知らせる)。前の値は `%LOCALAPPDATA%\dotfiles\state\privacy.previous.json` に残す (win/README.md の
        「プライバシーの設定」に戻し方)。

        読むのは Windows の runner だけ (WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsPrivacy` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の `win/hosts/*.toml`) の
        `[tools]` に `windowsPrivacy = true` を書く (all のホストで使わないなら false)。既定はグループで決まる (all なら win/ を配るマシンで on、
        minimum なら off)。

        false に戻しても、書いた値は戻さない (runner が見なくなるだけ。戻し方は win/README.md)。
      '';
    };

    windowsFiles.thorium.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に Thorium Reader (winget の `EDRLab.Thorium`。user スコープの nullsoft installer) を dotfiles が固定した版で入れるマシンか。
        既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        読むのは Windows の runner だけ (手順 `thorium`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsThorium` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の
        `win/hosts/*.toml`) の `[tools]` に `windowsThorium = true` を書く。user スコープなので UAC の確認は出ない。runner は入っていないときだけ
        入れ、入っている版の方が新しくても下げない (win/README.md の「Thorium Reader」)。

        false に戻しても、入れたものは消さない (runner が見なくなるだけ)。
      '';
    };

    windowsFiles.chrome.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に Google Chrome (winget の `Google.Chrome`。machine スコープの MSI) が入っていなければ入れるマシンか。
        既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。
        入れるときに UAC の確認が出るので、UAC の確認を通せない PC (会社の PC など) では書かない。

        読むのは Windows の runner だけ (手順 `chrome`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsChrome` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の
        `win/hosts/*.toml`) の `[tools]` に `windowsChrome = true` を書く (`windowsAgy` の `/browser` も要る)。版は固定しない (Chrome が
        自分で上げる。winget pin も足さない)。chrome.exe が Program Files か %LOCALAPPDATA% にあれば (winget 以外で入れた Chrome も)
        何もしない。入れるときだけ UAC の確認が 1 回出る (win/README.md の「Google Chrome」)。

        false に戻しても、入れたものは消さない (runner が見なくなるだけ)。
      '';
    };

    windowsFiles.onePassword.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.windowsFiles.enable'';
      example = true;
      description = ''
        Windows に 1Password のデスクトップアプリ (winget の `AgileBits.1Password` の MSIX) が入っていなければ入れるマシンか。
        既定はグループで決まる (all なら win/ を配るマシンで on、minimum なら off)。minimum のホストで入れるなら true を書く。

        読むのは Windows の runner だけ (手順 `1password`。WSL の setup に同じ手順は無い)。値は `~/.local/state/dotfiles/group.json` の
        `tools.windowsOnePassword` に落ちるが、WSL の setup は使わない。Windows の runner では、ホストの値 (dotfiles-private の
        `win/hosts/*.toml`) の `[tools]` に `windowsOnePassword = true` を書く。版は固定しない (1Password が自分で上げる。winget pin も
        足さない)。MSIX (Get-AppxPackage) か 1Password.exe (旧来の exe・machine スコープの MSI) があれば何もしない。MSIX はこのユーザーに
        入るので UAC の確認は出ない。サインインは手でする (win/README.md の「1Password」)。

        1Password を使う設定 (`onePassword.enable`。WSL の op の wrapper・git の署名) とは別の switch で、こちらはアプリを入れるだけ。
        false に戻しても、入れたものは消さない (runner が見なくなるだけ)。
      '';
    };

    exeExecTrace.enable = lib.mkOption {
      type = lib.types.bool;
      default = config.dotfiles.group == "all" && config.dotfiles.wsl.enable;
      defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.enable'';
      example = true;
      description = ''
        WSL から起動された Windows の .exe (ssh.exe など) を、起動元の祖先付きで常時記録するか。
        `wsl.enable = true` のときだけ使える (false のマシンで true にすると評価時に止まる)。既定はグループで決まる
        (all なら WSL で on、minimum なら off)。

        1Password の承認ダイアログは要求元を「Windows Terminal」としか出さず、承認した後は
        同じタブのどのプロセスもダイアログ無しで鍵を使える。要求元が分かるのは Linux 側で
        .exe の起動を見たときだけなので、eBPF のトレーサ (pkgs/pjp-exe-exec-trace) を systemd の
        system の unit で動かす (ADR 012)。

        true のとき home/modules/exe-exec-trace.nix が次を置く:

        - unit ファイル `~/.local/share/dotfiles/systemd/dotfiles-exe-exec-trace.service`。
          ExecStart は store の固定パス
        - PATH の `pjp-exe-exec-trace` (記録を読む `--pretty` 用)

        eBPF には root が要るので、switch だけでは動かない。unit を /etc/systemd/system へ
        入れるのは setup の手順 exe-exec-trace (中で sudo を呼ぶ) で、`~/dotfiles/setup --update`
        の最後に走る。トレーサを更新したときも --update で入れ替わる (sudo がパスワードを
        訊けずに飛ばしたら、setup の最後に知らせる)。false に戻して --update を打つと、
        入っている unit を止めて消す。

        記録は journald に残る:

            journalctl -u dotfiles-exe-exec-trace -o cat | pjp-exe-exec-trace --pretty

        承認ダイアログが出ている間に要求元をたどる `pjp-who-is-asking` は、この option に
        よらず `wsl.enable` のマシンの PATH に入る (root が要らないため)。
      '';
    };

    mtuGuard = {
      enable = lib.mkOption {
        type = lib.types.bool;
        default = config.dotfiles.group == "all" && config.dotfiles.wsl.enable;
        defaultText = lib.literalExpression ''config.dotfiles.group == "all" && config.dotfiles.wsl.enable'';
        example = true;
        description = ''
          WSL の eth0 の MTU が上限 (`maxMtu`) を超えるたびに、上限まで下げる見張りを置くか。
          `wsl.enable = true` のときだけ使える (false のマシンで true にすると評価時に止まる)。既定はグループで決まる
          (all なら WSL で on、minimum なら off)。

          VPN のトンネルの実効 MTU が eth0 の MTU より小さく、トンネルの奥から返る ICMP
          (Fragmentation Needed) が WSL (NAT) まで届かないと、実効 MTU を超える大きさのパケットが
          黙って捨てられ続ける (PMTU ブラックホール)。小さい通信は通るので、つながっているのに大きな
          送信 (Claude Code の API のリクエストなど) だけが止まる。WSL はホスト側のネットワークが
          変わるたびに (VPN の接続・切断など) eth0 の MTU を設定し直すので、`/etc/wsl.conf` の
          boot command のように起動時に 1 回下げるだけでは足りない。

          true のとき home/modules/wsl-mtu-guard.nix が unit ファイル
          `~/.local/share/dotfiles/systemd/dotfiles-wsl-mtu-guard.service` を生成する。ExecStart は
          store の固定パスの見張り (pkgs/pjp-wsl-mtu-guard) で、起動したときに 1 回と、eth0 のリンクの
          変化のたびに下げる。上げはしないので、VPN を使っていないときも上限のまま (パケットが少し
          小さくなるだけ)。

          MTU を変えるには root が要るので、switch だけでは動かない。unit を /etc/systemd/system へ
          入れるのは setup の手順 wsl-mtu-guard (中で sudo を呼ぶ) で、`~/dotfiles/setup --update` で走る
          (sudo がパスワードを訊けずに飛ばしたら、setup の最後に知らせる)。false に戻して --update を
          打つと、入っている unit を止めて消す。

          下げた記録は journald に残る:

              journalctl -u dotfiles-wsl-mtu-guard
        '';
      };

      maxMtu = lib.mkOption {
        type = lib.types.ints.between 1280 1500;
        default = 1350;
        example = 1300;
        description = ''
          見張りが保つ eth0 の MTU の上限。`mtuGuard.enable = true` のときだけ意味を持つ。
          下限は IPv6 の最小の MTU (1280)。

          既定の 1350 は、実効 MTU が 1382 のトンネルで測った上限に 32 バイトの余裕を持たせた値。
          トンネルの実効 MTU がもっと小さい回線では下げる。値を変えて `~/dotfiles/setup --update` を
          打つと、setup の手順が unit を入れ替えて起こし直す。見張りは上げないので、上げたときは
          `sudo ip link set dev eth0 mtu <値>` も打つ。
        '';
      };
    };

    # enable は dotfiles.onePassword.enable へ出した (上の imports の改名)。
    onePassword = {
      windowsUserName = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = config.dotfiles.wsl.windowsUserName;
        defaultText = lib.literalExpression "config.dotfiles.wsl.windowsUserName";
        example = "alice";
        description = ''
          1Password の op-ssh-sign のパス (`/mnt/c/Users/<名前>/AppData/...`) に使う
          Windows ユーザー名。WSL で `onePassword.enable = true` のときだけ必要
          (未設定なら評価時に止まる)。

          既定は `dotfiles.wsl.windowsUserName`。ふつうはそちらに書けばよく、
          ここに書くのは 1Password だけ別の名前を指したいときに限る
          (書けばこちらが勝つ)。
        '';
      };
    };
  };
}
