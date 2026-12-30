# このリポジトリ独自のオプション定義。
#
# 有効な組み合わせが構造に出るよう、WSL 固有の設定は dotfiles.wsl 配下へ入れ子にしている。
#
#   dotfiles.group                               設定グループ (minimum・almost・all。既定 minimum)。グループに入る道具の switch が既定で on になる
#   dotfiles.onePassword.enable                  1Password を使うか (WSL ならホスト側 Windows の、それ以外はこのマシンの。既定は all だけ on)
#   dotfiles.opReason.sshRelay.enable            op-reason の SSH の中継を WSL の側で使うか (WSL の ssh を op-reason-ssh に向ける。Windows の側は runner のホストの値。既定は all だけ on)
#   dotfiles.opReason.sshRelay.mode              その中継のモード (per-call・show-only。既定 per-call)
#   dotfiles.askReason.enable                    ask-reason (エージェントが人に何かを求めるコマンドの前に理由の窓を出す) を入れ、Claude Code・Codex・agy に hook を登録するか (既定は all の WSL だけ on。WSL)
#   dotfiles.git.identity.enable                 git の名前とメールを個人のアカウント (pollenjp・pollenjp-sub) にするか (既定は all だけ on)
#   dotfiles.wsl.enable                          WSL か
#   dotfiles.wsl.windowsUserName                 ホスト側 Windows のユーザー名 (1Password の op-ssh-sign のパスに使う)
#   dotfiles.wsl.windowsFiles                    やめた (WSL から win/ を Windows へ配る仕組み。書いても何もせず、消すよう警告する)
#   dotfiles.wsl.onePassword.windowsUserName     WSL で 1Password のパスに要る Windows ユーザー名 (既定は上の windowsUserName)
#   dotfiles.wsl.exeExecTrace.enable             WSL から起動された .exe を祖先付きで常時記録するか (ADR 012。既定は all だけ on。WSL)
#   dotfiles.wsl.mtuGuard.enable                 WSL の eth0 の MTU を上限まで下げ続ける見張り (system の unit) を置くか (既定は all だけ on。WSL)
#   dotfiles.wsl.mtuGuard.maxMtu                 その上限 (既定 1350。1280〜1500)
#   dotfiles.claude.enable                       Claude Code 一式 (設定・hook・skill・status line・plugin・claude の package) を入れるか (既定は all だけ on)
#   dotfiles.claude.tokens                       このホストのどのアカウント (default は素の claude。personal・work は宣言で token にする) に、どの claude setup-token の token を置いたか (呼び名・1Password の参照。値は持たない)
#   dotfiles.privateSkills.enable                private な skill 置き場 (agent-skills-private) を clone して繋ぐか (既定は all だけ on)
#   dotfiles.devTracker.enable                   Notion Dev Tracker (pjp-dev-tracker) を使うマシンか (既定は all だけ on)
#   dotfiles.devTracker.inbox.enable             やめた (旧 herdr のハブの見回り役の systemd の unit。書いても何もせず、消すよう警告する)
#   dotfiles.notion.profile                      Notion へ書く skill が既定に使う宛先のプロファイル名
#   dotfiles.notion.routes                       作業中の repo から宛先のプロファイルを決める、このマシンだけの規則
#   dotfiles.notion.override                     プロファイルの値をこのマシンだけ差し替える
#   dotfiles.notion.tokens                       このマシンで Notion の API キーを使うプロファイルと、その種類 (integration・personal)・1Password の項目の参照 (値は持たない)
#   dotfiles.github.tokens                       このホストで使う GitHub の token (PAT) の置き場の宣言 (ホスト名ごとの account・label・1Password の参照。値は持たない)
#   dotfiles.agents.gitViaGh.enable              エージェントの git と plugin の取得・fetch 系の abbr / alias・setup の取得・hc の core の env を gh の資格情報 (HTTPS) で GitHub へ通すか
#   dotfiles.agents.prAssignee                   PR 作成時の既定 Assignee (null なら @me。@me または GitHub ユーザー名)
#   dotfiles.agents.videoOffer.autoStart.enable  設計・PR のときに解説動画の短尺を答えを待たずに作り始めるか (既定 false: 先に聞く)
#   dotfiles.agents.heavyJobs.limitPercent       重い処理 (動画の書き出し・推論など) が使ってよい CPU とメモリの、マシン全体に対する割合 (既定 70)
#   dotfiles.agents.sshAgentNotice.extraCommands 中で ssh を打つ道具のうち、打つ前に「1Password の承認が出るかも」と知らせるもの
#   dotfiles.agents.iacGuard.enable              エージェントが打つ terraform・tofu・terragrunt の apply など (実物を変える操作) を hook で止めるか (既定 true)
#   dotfiles.mq.worker                           pjp mq の release 専用ワーカーの、このホストだけの cli・アカウント・強さ (既定 null: 共通の設定に従う)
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
#   dotfiles.glab.enable                         GitLab CLI (glab。nixpkgs の package) を入れるか (既定は almost・all で on、minimum で off)
#   dotfiles.codex.enable                        Codex CLI (OpenAI のコーディング エージェントの CLI。GitHub の release の package) を入れるか (既定は all だけ on)
#   dotfiles.agy.enable                          Antigravity (agy) 一式 (設定・skill・rule・hook・status line・mise の agy・agy-git・abbr/alias a) を入れるか (既定は all だけ on)
#   dotfiles.herdr.enable                        やめた (旧 herdr の TUI。書いても何もせず、消すよう警告する)
#   dotfiles.herdr.hub.enable                    集約ハブ (Windows の herdr-app のハブ。表の herdrHub) を使うか。Linux では何もしない (既定は all だけ on)
#   dotfiles.herdrCore.enable                    herdr-core (hc) を入れるか (既定は all だけ on。Linux。herdr-app が SSH でつなぐ machine の側に要る)
#   dotfiles.herdrApp.enable                     herdr-app (desktop app) の Linux 版を入れるか (既定は all だけ on。Linux で herdrCore.enable も true のとき)
#   dotfiles.herdrApp.mods.enable                dotfiles のキーと自作の mod を Linux の herdr-app に配り、GNOME の Ctrl+Alt+←→ を空けるか (既定は hub.enable と同じ。明示したホストだけ)
#   dotfiles.herdrApp.hub.enable                 ハブの mod pjp-spaces と layout pjp-main も配るか (既定 false。ハブを持つ desktop のホストで明示する)
#   dotfiles.linger.enable                       systemd の linger を setup が有効にするか (既定は herdrCore.enable と同じ。ログアウトしても user の service を止めない)
#   dotfiles.osCaBundle.enable                   自前の証明書の束を持つツールを、環境変数で OS の信頼ストアに寄せるか (Linux。minimum の道具。既定 true)
#   dotfiles.osCaBundle.requestsCaBundle.enable  そのうち REQUESTS_CA_BUNDLE も入れるか
#
# 道具の switch の既定は、グループ (lib/groups.nix の表) に入るかと、そのマシンの環境 (WSL か・Linux か) で決まる。
# 式は表を読まずに素で書く (`builtins.elem config.dotfiles.group [ "almost" "all" ] && …`。dotfiles-private の hostmap の読み手がたどれる形)。表と合うかは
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

  # 書かなければ null になる option (type は、書いたときの値の型)
  orNull =
    option:
    lib.mkOption (
      option
      // {
        type = lib.types.nullOr option.type;
        default = null;
      }
    );

  # やめた段の switch (ADR 057 の ② AI の道具・③ 個人の道具)。書いたホストは評価で止め、道具の switch を書くよう案内する
  removedTier =
    name: tools:
    lib.mkRemovedOptionModule [ "dotfiles" name "enable" ] ''
      段の switch (dotfiles.${name}.enable) はやめました。設定グループは minimum・almost・all の 3 つ (道具の集合) になりました
      (dotfiles-private の ADR 109・168)。group = "minimum"; にして、使う道具の switch (${tools} など) をホストのファイルに書いてください
      (dotfiles の nix/README.md の「設定グループ」の「前のグループから移す」)。
    '';

  # やめた道具の switch (旧 herdr をやめたときの dotfiles.herdr.enable・dotfiles.devTracker.inbox.enable)。WSL から win/ を配る仕組みを
  # やめたときの dotfiles.wsl.windowsFiles (下の名前を全部まとめて受ける attrs。options.dotfiles.wsl の中) も同じ扱い。removedTier と違って評価を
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
        Windows の herdr-app・herdr-core は Windows の runner のホストの値の [tools] windowsHerdr です (nix/README.md の「旧 herdr をやめた」)。
      '';
    }
    {
      path = [
        "dotfiles"
        "wsl"
        "windowsFiles"
      ];
      text = ''
        dotfiles.wsl.windowsFiles はやめました (WSL の setup が repo 直下の win/ を Windows へ配る仕組みと、Windows の道具の switch)。
        書いても何もしないので、ホストのファイルから wsl.windowsFiles の行を全部消してください。Windows は Windows の runner
        (dotfiles apply) が受け持ち、Windows の道具はホストの値 (dotfiles-private の win/hosts/*.toml) の [tools] windowsXxx で
        選びます (win/README.md の「ホストの値」)。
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
    # 値は minimum・almost・all (lib/groups.nix の groups)。やめたグループ (ADR 057 の personal・company・client) と知らない名前は、apply が
    # 案内を出して評価を止める (enum の型の誤りの文では、何に書き直すかが出ないため)
    type = lib.types.str;
    apply = groups.checkGroup;
    default = "minimum";
    example = "all";
    description = ''
      このホストの設定グループ (dotfiles-private の docs/adr/109_host_groups_minimum_all_*・docs/adr/168_win_cua_driver_mcp_*)。グループは道具の集合で、グループに入る
      道具の switch は全部既定で on、入らない道具は既定で off になる。表は lib/groups.nix、グループごとの既定は nix/groups.md。

      | グループ | 入る道具 |
      | --- | --- |
      | minimum (既定) | どの PC にも初めからあってほしいもの: switch の無い基本の道具 (shell・starship・git・ssh・vim・tmux・CLI・mise・direnv・python) と、`osCaBundle.enable`・`cleanup.enable` |
      | almost | all から all だけの Windows 道具 (`windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval`・`windowsVsCode`) を除いたもの (Linux の道具は all と同じ、Windows はこれらだけ既定で off) |
      | all | 道具を全部 (minimum・almost の全部と、`windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval`・`windowsVsCode` を含むほかの道具の switch の全部) |

      ほとんどのホストは minimum にして、使う道具をホストのファイルで足す (`claude.enable = true;` など)。グループを書かないホストは
      minimum。グループに入る道具でも、そのマシンの環境 (WSL か・Linux か) で効かないものは既定で off になる
      (`exeExecTrace` は WSL だけ、など)。Windows の道具 (`windowsXxx`) は Nix の option を持たず、Windows の runner のホストの値
      (`win/hosts/*.toml` の `[tools]`) で選ぶ (既定は同じ表から書き出す `win/runner/groups.json`)。

      mkHome の引数で `group = "minimum";` のように選ぶ (dotfiles-private に登録したファイルか、ローカル flake の tmp)。どれも option の
      既定なので、ホストのファイルはどの道具も素の値で上書きできる。値は `~/.local/state/dotfiles/group.json` (home/modules/group.nix) に
      落ち、setup は off の道具の手順を飛ばす。書き方と、前のグループ (personal・company・client。ADR 057) から移す行は nix/README.md
      「設定グループ」。
    '';
  };

  options.dotfiles.git.identity.enable = lib.mkOption {
    type = lib.types.bool;
    default = builtins.elem config.dotfiles.group [
      "almost"
      "all"
    ];
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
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
      builtins.elem config.dotfiles.group [
        "almost"
        "all"
      ]
      && (!config.dotfiles.wsl.enable || config.dotfiles.wsl.onePassword.windowsUserName != null);
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ] && (!config.dotfiles.wsl.enable || config.dotfiles.wsl.onePassword.windowsUserName != null)'';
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
        builtins.elem config.dotfiles.group [
          "almost"
          "all"
        ]
        && config.dotfiles.onePassword.enable
        && config.dotfiles.wsl.enable;
      defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ] && config.dotfiles.onePassword.enable && config.dotfiles.wsl.enable'';
      example = true;
      description = ''
        op-reason (自作の OSS。WSL の op の wrapper) の SSH の中継 (`op-reason.exe --ssh-agent`。1Password の SSH agent の前に
        立ち、鍵を使う呼び出しごとに「誰が・何のために」を窓に出して許可させる) を、WSL の側で使うマシンか。既定はグループで決まる
        (all なら、下の使えるマシンで on。minimum なら off で、ssh は 1Password の agent に直に行く)。使えるのは WSL +
        1Password のマシン (`wsl.enable`・`onePassword.enable` が true) だけ (ほかで true にすると評価で止まる)。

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

  options.dotfiles.askReason.enable = lib.mkOption {
    type = lib.types.bool;
    default =
      builtins.elem config.dotfiles.group [
        "almost"
        "all"
      ]
      && config.dotfiles.wsl.enable;
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ] && config.dotfiles.wsl.enable'';
    example = true;
    description = ''
      ask-reason (自作の OSS。AI のコーディング エージェントが人に何かを求めるコマンド (UAC・ブラウザのサインインなど) を打つ直前に、
      理由の窓を出す) を入れ、Claude Code・Codex・agy に hook (`ask-reason hook claude|codex|agy`) を登録するか。既定はグループで決まる
      (all なら WSL のマシンで on、minimum なら off)。

      true のとき (WSL だけ): home.packages に ask-reason (`nix/pkgs/ask-reason`。Release の静的な実行ファイルを版と SHA-256 で固定したもの)
      を入れ、hook の入口 (`~/.local/share/dotfiles/hooks/ask-reason`。世代に属さず、ask-reason が無ければ何も答えずに 0 で終わる) を置き、
      `~/.local/state/dotfiles/ask-reason.json` の hook を on にして、setup が Claude Code・Codex・agy に入口を hook として登録する (false に
      戻すと、dotfiles が登録したものを外す)。Claude Code の PreToolUse は `onFailure: "block"` なので、起きない command を登録すると全部の
      shell のコマンドが止まる。入れるのと登録するのを、この 1 つの switch で揃える。

      窓は Windows の `ask-reason.exe` が出す。WSL では、包みが Windows の `ask-reason.exe` の場所 (`ASK_REASON_EXE`。Windows の runner が
      入れる既定の置き場所) を既定にする。Windows の側は、Windows の runner (`dotfiles apply`) がホストの値の `[tools] windowsAskReason = true`
      で入れる (同じ PC で両方を on にする。nix/README.md の「ask-reason」)。WSL でない Linux には窓が無い (ask-reason は呼び出しを記録する
      だけで、待つ規則のコマンドは止める) ので、true を書いても入れない (all でも既定は off)。
    '';
  };

  options.dotfiles.claude = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = builtins.elem config.dotfiles.group [
        "almost"
        "all"
      ];
      defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
      example = false;
      description = ''
        Claude Code 一式を入れるか。既定はグループで決まる (all なら on、minimum なら off)。

        true のとき入るもの: `~/.claude` の CLAUDE.md・hook・skill・agent・command・status line と、`~/.local/state/dotfiles/` の
        Claude Code 向けの state (home/modules/claude.nix)、`claude-<名前>` のコマンド、fish・bash の abbr / alias の `c`、`claude` の
        package (nix/pkgs/claude-code。GitHub の release の build 済みの binary を、Windows と同じ版 (releases.json) で)。setup の
        手順では bootstrap-claude-* (plugin・hook と status line の登録・env・footer のリンク・skillOverrides・アカウントの dir)。

        false なら、どれも入れない (setup は bootstrap-claude-* を飛ばす。前に入れたもの (前の mise の claude など) は消さない)。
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
    default = builtins.elem config.dotfiles.group [
      "almost"
      "all"
    ];
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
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
      default = builtins.elem config.dotfiles.group [
        "almost"
        "all"
      ];
      defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
      example = true;
      description = ''
        このマシンで Notion Dev Tracker (pjp-dev-tracker skill) を使うか。

        1 つの値から 2 つが決まる:

        - `~/.claude/CLAUDE.md`・`~/.gemini/AGENTS.md`・`~/.codex/AGENTS.md` の「タスク管理」の節。
          true なら `files/agents/INSTRUCTIONS.dev-tracker.md` を連結し、false かつ `ccPages.enable` が true なら
          `files/agents/INSTRUCTIONS.cc-pages-tracker.md` を連結し、どちらも false なら連結しない
        - `~/.local/state/dotfiles/claude-skill-overrides.json` / `agy-skills.json` / `codex-skills.json` の無効 skill 制御。
          false なら `pjp-dev-tracker` が各エージェントの一覧から消え、代わりに `ccPages.enable` が true のときだけ
          `pjp-cc-pages-tracker` が有効になる。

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

  options.dotfiles.github = {
    tokens = lib.mkOption {
      # 型は anything にし、形 (表か・ホスト名・知らないキー・account・label・item) は lib/github-tokens.nix の assertions
      # (home/modules/github.nix が渡す) だけで見る。attrsOf submodule・str などの型の誤りの文は定義の値をそのまま出すので、
      # 宣言に生の token を書いてしまったときに評価の誤りの文から端末や CI のログへ値が出る。
      type = lib.types.anything;
      default = { };
      example = lib.literalExpression ''
        {
          "github.com" = {
            account = "bot-user";
            item = "op://<vault の ID>/<項目の ID>/<欄の ID>";
          };
        }
      '';
      description = ''
        このホストで使う GitHub の token (PAT) の置き場の宣言。キーは GitHub のホスト名 (`"github.com"` など。英小文字・数字で始まり
        英小文字・数字で終わる、英小文字・数字・`.`・`-` だけで 64 字まで)。値 (token) はここに書かない。

        値は表で、書けるのは次の 3 つだけ:

        - `account` (必須): GitHub のユーザー名 (英数字で始まり英数字で終わる、英数字と `-` のみ 1〜39 字)
        - `label` (任意): token の呼び名 (英小文字・数字で始まり英小文字・数字・`.`・`-`・`_` のみ 64 字まで。省略時は `account` を小文字化した値)
        - `item` (任意、既定 `null`): 元の token を置いた 1Password の欄までの参照 (`op://<vault>/<項目>/<欄>`、セクションがあれば
          `op://<vault>/<項目>/<セクション>/<欄>`)

        home/modules/github.nix が `~/.local/state/dotfiles/github-tokens.json` に書き出す (宣言が無くても `{"hosts":{}}` を置く)。
        `pjp token-push` がこれを読み、1Password から各マシンへ token を配る。

        表でない・ホスト名の形が違う・知らないキー・`account`・`label`・`item` の形が違うと評価で止まる (止めるときの文に書いた字は出さない)。
        mkHome の引数 (`github.tokens = { … };`) でも、modules (`dotfiles.github.tokens`) でも書ける。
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
        hook (`video-offer-nudge.sh`) が読む。skill と共通指示を配るときの条件 `<!-- @host: videoAutoStart -->` にもなり、
        false のホストには、答えを待たずに作り始める文を配らない。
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

    prAssignee = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "alice";
      description = ''
        このホストでエージェントが PR を作るときの既定 Assignee。`null` (既定) なら `@me` (gh で認証しているユーザー)。
        設定する場合は `"@me"` または GitHub ユーザー名形式 (`^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$`) のみ許可
        (不正な値は lib/pr-assignee.nix の assertion で評価を止める)。

        値は `~/.local/state/dotfiles/pr-assignee.json` (`{"assignee":null}` または `{"assignee":"alice"}`) に落ち
        (home/modules/agents.nix)、設定時のみ各エージェント (Claude Code の `settings.json` の `env`、`agy-git`、`codex-git`、
        `herdr-core`) へ環境変数 `PJP_PR_ASSIGNEE` を渡す。`pr-assignee-nudge` hook と `pjp-gh-pr-create` skill がこれを読む。
      '';
    };
  };

  options.dotfiles.mq.worker = lib.mkOption {
    type = lib.types.nullOr (
      lib.types.submodule {
        options = {
          cli = lib.mkOption {
            # dotfiles-ref.LINT.IfChange(mq-worker-cli)
            type = lib.types.enum [
              "claude"
              "agy"
              "codex"
            ];
            # dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/model.rs:mq-worker-cli, win/runner/src/host.rs:mq-worker-cli)
            example = "claude";
            description = "ワーカーに使う CLI。";
          };
          account = orNull {
            # 値の形は lib/mq-worker.nix が見る (型で断ると、書いた字が評価の誤りの文に出る)
            type = lib.types.str;
            example = "work";
            description = ''
              claude で起こすときのアカウント (claude-account の名前。`claude-work` なら `work`)。`default` は素の claude (~/.claude)。CLI が claude に
              決まらなければ使わない。
            '';
          };
          level = orNull {
            # dotfiles-ref.LINT.IfChange(agent-level-names)
            type = lib.types.enum [
              "L1"
              "L2"
              "L3"
              "L4"
            ];
            # dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-core/src/agent_level.rs:agent-level-names, win/runner/src/host.rs:agent-level-names)
            example = "L2";
            description = "性能レベル (弱い順に L1〜L4)。model と effort は、対応表 (`pjp agent level`) のその CLI の列から引く。";
          };
          model = orNull {
            # pjp mq の読み方 (空・- で始まる・空白・制御文字は不可) に、TOML の字の囲みを壊す " と \ を足して断る
            type = lib.types.strMatching ''[^-[:space:][:cntrl:]"\][^[:space:][:cntrl:]"\]*'';
            example = "claude-opus-5-6";
            description = "その CLI に渡す model。`default` なら CLI の既定のモデル。";
          };
          effort = orNull {
            # dotfiles-ref.LINT.IfChange(mq-worker-effort)
            type = lib.types.enum [
              "low"
              "medium"
              "high"
              "xhigh"
              "max"
            ];
            # dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/model.rs:mq-worker-effort, win/runner/src/host.rs:mq-worker-effort)
            example = "high";
            description = "その CLI に渡す effort。";
          };
        };
      }
    );
    default = null;
    example = lib.literalExpression ''
      {
        cli = "claude";
        level = "L2";
      }
    '';
    description = ''
      `pjp mq` が自動で起こす release 専用ワーカーの、このホストだけの CLI とアカウントと強さ。`cli` は要る。強さは、書かない (共通の設定に従う)・
      `level`・`model` と `effort` の両方のどれか (ほかの組は評価で止まる)。`account` は `cli` が claude でなくても書ける
      (claude を決めている repo のワーカーに効く)。このホストの値にも共通の設定にも無ければ、素の claude で起こす。
      書いたホストでは、手元の共通の設定 (`~/.config/pjp/mq.toml`) と `hub.toml` より先に効く (repo の `.pjp/mq.toml` が CLI を決めていれば、
      そちらが先)。null (既定) なら共通の設定に従い、CLI がどこにも無ければ、ログイン済みのものを順に探す。

      home/modules/pjp-tools.nix が `~/.local/state/dotfiles/mq.host.toml` に書き出し (pjp の入るホストだけ)、`~/dotfiles/setup --update` の
      bootstrap-mq-config.sh が `~/.config/pjp/mq.host.toml` から symlink で張る。効いているかは `pjp mq doctor <repo>` で見る。
    '';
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
    default = builtins.elem config.dotfiles.group [
      "almost"
      "all"
    ];
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
    example = true;
    description = ''
      cursor-agent (Cursor の CLI) を mise で入れるか。既定はグループで決まる (all なら on、minimum なら off)。minimum のホストで
      入れるなら、そのホストの modules
      (dotfiles-private の `nix/hosts/<ホスト>.nix` か、ローカル flake の tmp。mkHome の引数ではない) で true にする。

      - true: nix/scripts/bootstrap-mise.sh が `~/dotfiles/setup --update` のたびに、出てから agy と同じ遅延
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
        builtins.elem config.dotfiles.group [
          "almost"
          "all"
        ]
        && pkgs.stdenv.hostPlatform.isLinux
        && config.dotfiles.claude.enable;
      defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ] && pkgs.stdenv.hostPlatform.isLinux && config.dotfiles.claude.enable'';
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
    default = builtins.elem config.dotfiles.group [
      "almost"
      "all"
    ];
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
    example = false;
    description = ''
      cc-pages (cc-page のページを見せるローカル web ビューア。public OSS の pollenjp/cc-pages) を入れるか。既定はグループで決まる
      (all なら on、minimum なら off)。

      true のとき、home/modules/cc-pages.nix が systemd の user service (cc-pages.service) と、port を選んだマシンの
      `~/.config/cc-pages/config.toml` を置き、setup の bootstrap-cc-pages.sh が clone・build して daemon を起こす。
      また `devTracker.enable` が false のホストでは、`pjp-cc-pages-tracker` skill と共通指示の簡易タスク管理節も有効になる。
      false ならどちらも置かず、setup は bootstrap-cc-pages を飛ばす (前に build した `~/bin/cc-pages` と clone は消さない)。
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
    default = builtins.elem config.dotfiles.group [
      "almost"
      "all"
    ];
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
    example = false;
    description = ''
      ntn (Notion の CLI。nix/pkgs/ntn) を入れるか。既定はグループで決まる (all なら on、minimum なら off)。

      true のとき home.packages に ntn を入れ、`~/.local/state/dotfiles/ntn.json` (`ntn.keyring`) を置く。false ならどちらも置かず、
      setup は bootstrap-ntn・bootstrap-path-shadow を飛ばす。Windows の ntn は Windows の runner のホストの値の `[tools] windowsNtn`。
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

  options.dotfiles.glab.enable = lib.mkOption {
    type = lib.types.bool;
    default = builtins.elem config.dotfiles.group [
      "almost"
      "all"
    ];
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
    example = true;
    description = ''
      GitLab CLI (`glab`。nixpkgs の `pkgs.glab`) を入れるか。既定はグループで決まる (almost・all で on、minimum で off)。
      minimum のホストで入れるなら、そのホストの modules (dotfiles-private の `nix/hosts/<ホスト>.nix` か、ローカル flake の tmp) で true を書く。

      true のとき `home.packages` に `pkgs.glab` を入れる (`programs.glab` は使わず、認証設定 `~/.config/glab-cli/config.yml` は
      `glab auth login` に任せる。`programs.gh` を使わないのと同じわけ)。版は `nix/flake.lock` の nixpkgs の pin で決まる。
      Windows の GitLab CLI は Windows の runner のホストの値の `[tools] windowsGlab`。
    '';
  };

  options.dotfiles.codex.enable = lib.mkOption {
    type = lib.types.bool;
    default = builtins.elem config.dotfiles.group [
      "almost"
      "all"
    ];
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
    example = true;
    description = ''
      Codex CLI (OpenAI のコーディング エージェントの CLI。公式の GitHub の release の package) を入れるか。既定はグループで決まる (all なら
      on、minimum なら off)。minimum のホストで入れるなら true を書く。

      true のとき home.packages に `nix/pkgs/codex` を入れる (版と sha256 は Windows と共通の `nix/pkgs/codex/releases.json`。`codex` の
      自己更新では上がらない)。設定とログイン
      (`~/.codex`) は dotfiles では扱わない (codex を起こして手でログインする)。Windows の Codex CLI は Windows の runner の
      ホストの値の `[tools] windowsCodex`。
    '';
  };

  options.dotfiles.agy.enable = lib.mkOption {
    type = lib.types.bool;
    default = builtins.elem config.dotfiles.group [
      "almost"
      "all"
    ];
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
    example = true;
    description = ''
      Antigravity (`agy`) 一式を入れるか。既定はグループで決まる (all なら on、minimum なら off)。minimum のホストで入れるなら、そのホストの
      modules (dotfiles-private の `nix/hosts/<ホスト>.nix` か、ローカル flake の tmp) で true を書く。

      true のとき入るもの: `~/.gemini/AGENTS.md`・`~/.gemini/config/skills/` の公開 skill・guard script と adapter・status line の script・
      git の環境変数だけを `agy` に渡す wrapper `agy-git` (home/modules/agy.nix)、fish・bash の abbr / alias の `a`。setup の手順では、
      mise の `agy` (`aqua:google-antigravity/antigravity-cli`。bootstrap-mise.sh) と `bootstrap-agy-*` (private な skill と rules の変換・
      `~/.gemini/config/hooks.json` の登録・`~/.gemini/antigravity-cli/settings.json` の statusLine)。

      `claude.enable = false` のホストでも単独で動く。false ならどれも入れず、setup は `bootstrap-agy-*` を飛ばして mise の agy を入れない
      (前に入れたものは消さない)。Windows の Antigravity (`agy`) は Windows の runner のホストの値の
      `[tools] windowsAgy`。
    '';
  };

  options.dotfiles.herdr = {
    # やめた (旧 herdr の TUI。上の retiredSwitch)
    enable = retiredSwitch "旧 herdr の TUI";

    hub.enable = lib.mkOption {
      type = lib.types.bool;
      default = builtins.elem config.dotfiles.group [
        "almost"
        "all"
      ];
      defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ]'';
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
    default =
      builtins.elem config.dotfiles.group [
        "almost"
        "all"
      ]
      && pkgs.stdenv.hostPlatform.isLinux;
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ] && pkgs.stdenv.hostPlatform.isLinux'';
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

  options.dotfiles.herdrApp.enable = lib.mkOption {
    type = lib.types.bool;
    default =
      builtins.elem config.dotfiles.group [
        "almost"
        "all"
      ]
      && pkgs.stdenv.hostPlatform.isLinux
      && config.dotfiles.herdrCore.enable;
    defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ] && pkgs.stdenv.hostPlatform.isLinux && config.dotfiles.herdrCore.enable'';
    example = true;
    description = ''
      herdr-app (herdr の desktop app) の Linux 版を入れるか (home/modules/herdr-app.nix・pkgs/herdr-app)。Linux のホストだけで、
      既定はグループで決まる (all なら Linux で `herdrCore.enable` も true のとき on、minimum なら off)。効くのは `herdrCore.enable` も
      true のマシンだけ (app の terminal は手元の herdr-core が持つ)。

      公式の Linux 版を、Windows の herdr-app と同じ版で入れる (版と sha256 は nix/pkgs/herdr-core/releases.json の app)。
      `herdr-app` を home.packages に入れ、アプリの一覧 (`Herdr`) とアイコンも置く。app の自己更新の取得元 (`HERDR_RELEASES_URL`) は、
      包みが固定した版だけを載せたフィードにする (固定した版より先へ上がらない)。GPU の driver は NixOS の /run/opengl-driver から読むので、
      NixOS の desktop のホストで使う (nix/README.md の「herdr-app (Linux) を Nix で入れる」)。

      minimum のホストで入れるなら、そのホストの modules (dotfiles-private に登録したファイルか、ローカル flake の tmp) で true にする。
      dotfiles のキーと自作の mod は、この switch では配らない (下の `herdrApp.mods.enable`・`herdrApp.hub.enable`)。
    '';
  };

  options.dotfiles.herdrApp.mods.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.dotfiles.herdrApp.hub.enable;
    defaultText = lib.literalExpression "config.dotfiles.herdrApp.hub.enable";
    example = true;
    description = ''
      dotfiles のキー (win/herdr-app/keys.json) と自作の mod (win/herdr-app/mods/ の pjp-prefix・pjp-worktree-remove・pjp-convo-tree・
      pjp-mq-sidebar・pjp-attention-tray・pjp-nav-history・pjp-sidebar-tabs・pjp-hub-panel) を、この Linux の herdr-app の home (~/.config/herdr-app) に配るか。配るのは setup の手順
      bootstrap-herdr-app (Windows の runner の herdr-app-keys・herdr-app-mods と同じ決まり。nix/README.md の
      「herdr-app (Linux) のキーと mod」)。GNOME のワークスペースを左右へ移るキーも `Ctrl+Alt+←→` から `Ctrl+Super+←→` に替える
      (layout pjp-main の `Ctrl+Alt+←→` を herdr-app に届けるため。home-manager の dconf.settings)。

      グループでは on にならず、既定は `herdrApp.hub.enable` と同じ (ハブを持つホストは自分で書かなくても on)。herdr-app を手で使う
      desktop のホストで、ホストのファイルに明示して true にする (ヘッドレスのサーバーには書かない)。効くのは `herdrApp.enable` と
      `herdrCore.enable` も true のマシンだけで、そうでなければ評価で止める。false にしても、前に配ったキーと mod は消さない。
    '';
  };

  options.dotfiles.herdrApp.hub.enable = lib.mkOption {
    type = lib.types.bool;
    default = false;
    example = true;
    description = ''
      この Linux の herdr-app をハブ (pjp-hc-hub) の画面にするか。true なら、`herdrApp.mods.enable` のキーと mod に加えて、ハブの mod
      pjp-spaces (space の行の 2 行目の会話の印) を置き、同梱の layout main を写した layout pjp-main の sidebar の Spaces を pjp-spaces に
      替え、ConvTree・MQ・Spaces・Agents をタブで切り替え、要判断トレイ (sidebar-attention) と履歴ナビゲーション (nav-history) を足す形にする
      (setup の手順 bootstrap-herdr-app。Windows の runner の herdr-app-pjp-spaces と同じ決まり)。初めて作るときは、開いている窓の表示を
      pjp-main に替える。

      グループでは on にならない (既定 false)。ハブを持つ desktop のホストで、ホストのファイルに明示して true にする。
      `herdrApp.mods.enable` も要る (既定はこの値に従う。false と書くと評価で止める)。Windows の集約ハブの switch
      (`herdr.hub.enable`。表の herdrHub) とは別で、そちらは Linux では何もしない。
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
      (cc-pages・T3 Code) も、同じわけで止まらなくなる。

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

        使うのは `onePassword.windowsUserName` の既定値 (1Password の op-ssh-sign のパス)。

        Linux 側のユーザー名 (home.username) とは別物なので、マシンごとに
        mkHome の引数で指定する (dotfiles-private に登録したファイルか、ローカル flake の
        tmp)。値は WSL 上で次を実行すると判る:

            pwsh.exe -NoProfile -Command '$env:USERNAME'

        Nix の評価は純粋なのでこのコマンドを評価時に実行して自動取得すること
        はできない (getEnv や --impure は nix flake check を壊す)。
      '';
    };

    # やめた (WSL の setup が repo 直下の win/ を Windows へ配る仕組みと、Windows の道具の switch。上の retiredWarnings)。Windows の
    # 受け持ちは Windows の runner (win/runner/。ホストの値は dotfiles-private の win/hosts/*.toml) だけになった。Windows の道具の
    # switch は表 (lib/groups.nix の runnerOnlyTools) にだけ残り、runner の [tools] windowsXxx で書く。どの下の名前を書いても
    # 何もせず、消すよう警告する (書いたホストの評価は止めない)
    windowsFiles = lib.mkOption {
      type = lib.types.attrs;
      visible = false;
      description = "やめた (WSL から win/ を Windows へ配る仕組みと、Windows の道具の switch)。書いても何もしない (書いたホストには消すよう警告する)。";
    };

    exeExecTrace.enable = lib.mkOption {
      type = lib.types.bool;
      default =
        builtins.elem config.dotfiles.group [
          "almost"
          "all"
        ]
        && config.dotfiles.wsl.enable;
      defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ] && config.dotfiles.wsl.enable'';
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
        default =
          builtins.elem config.dotfiles.group [
            "almost"
            "all"
          ]
          && config.dotfiles.wsl.enable;
        defaultText = lib.literalExpression ''builtins.elem config.dotfiles.group [ "almost" "all" ] && config.dotfiles.wsl.enable'';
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
