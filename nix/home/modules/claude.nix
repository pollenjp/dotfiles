# Claude Code の設定。
#
# nix/files/claude/ 配下を ~/.claude/ へ配置する。
#
#   files/agents/head/linux-claude.md + files/agents/INSTRUCTIONS.md -> ~/.claude/CLAUDE.md (全セッションで読まれる指示)
#   files/agents/INSTRUCTIONS.dev-tracker.md  「タスク管理」の節。
#                                        dotfiles.claude.devTracker.enable のマシンでだけ
#                                        CLAUDE.md の末尾に連結する (下記)
#
#   CLAUDE.md の最初の「## 」の行より前 (Nix 管理の話) は、手元だけの冒頭。Claude Code on the web (cloud)
#   の VM では scripts/claude-cloud/bootstrap-claude-cloud.sh がそこを cloud の冒頭に差し替え、最初の「## 」
#   から後ろを写す (ADR 034)。手元と cloud の両方に効かせたい指示は「## 」の節に書く
#   files/claude/statusline-command.sh -> ~/.claude/statusline-command.sh
#                                     (先頭の 📄top の port を dotfiles.ccPages.port で埋める。下記)
#   files/claude/hooks/<name>.sh   -> ~/.claude/hooks/<name>.sh   (フック。登録は bootstrap-claude-hook.sh)
#   files/claude/hooks/footer-links-archive.mjs -> ~/.claude/hooks/footer-links-archive.mjs
#                                     (Stop フック footer-links-archive.sh の本体。入口が PATH の node で起こす。下記)
#   dotfiles.claude.sshAgentNotice.extraCommands -> ~/.local/state/dotfiles/claude-ssh-agent-notice.json
#                                     (ssh-agent-notice.sh が読む、中で ssh を打つ道具の一覧。下記)
#   dotfiles.claude.iacGuard.enable -> ~/.local/state/dotfiles/claude-iac-guard.json
#                                     (install-iac-guard.sh が読む、IaC の実物を変える操作を止めるか。下記)
#   dotfiles.claude.notion.tokens -> ~/.local/state/dotfiles/notion-tokens.json
#                                     (Notion の API キーを使うプロファイルと種類。setup の bootstrap-notion-tokens.sh と
#                                     claude-skills の棚卸しの skill が読む。下記)
#   dotfiles.claude.tokens -> ~/.local/state/dotfiles/claude-tokens.json
#                                     (どのアカウントにどの claude setup-token の token を置いたか。claude-account audit が読む。
#                                     default (素の claude) を宣言すると、素の claude の wrapper も置く。下記)
#   (op-reason-guard.sh が読む ~/.local/state/dotfiles/claude-op-reason.json は home/modules/op-reason.nix が書く)
#   files/claude/footer-links.json -> ~/.local/state/dotfiles/claude-footer-links.json
#                                     (settings.json の footerLinksRegexes に写す値。cc-page の規則の
#                                     port を dotfiles.ccPages.port で埋める。下記)
#   files/claude/skills/<name>/ -> ~/.claude/skills/<name>  (ディレクトリ単位)
#   files/claude/agents/<name>.md   -> ~/.claude/agents/<name>.md
#   files/claude/commands/<name>.md -> ~/.claude/commands/<name>.md
#   pkgs.herdr の share/skills/herdr/herdr/ -> ~/.claude/skills/herdr  (パッケージ同梱の skill。下記)
#   pkgs/herdr-core の `hc --skill` から作る SKILL.md -> ~/.claude/skills/hc  (herdr-core を入れるホストだけ。下記)
#
# ## なぜ skills/ agents/ commands/ ごとではなく中身を 1 つずつ配置するのか
#
# ~/.claude/ 配下は **Claude Code 自身が書き換える**。skills/ には manifest.json
# (lastUpdated を持つ) があり、Anthropic 配信の skill (pdf / docx / xlsx / pptx など)
# がここへ入る。ディレクトリごと store の symlink にすると、それらの導入・更新が壊れる。
#
# 一方 manifest.json に載っていない skill ディレクトリが共存できることは確認済み
# (session-start-hook が実例)。中身を 1 つずつ配置すれば、Claude Code 管理のものと
# **兄弟として並ぶ**だけで衝突しない。
#
#   ~/.claude/skills/
#   ├── manifest.json      <- Claude Code 管理 (実ファイル)
#   ├── pdf/  docx/  ...   <- Claude Code 管理 (実ディレクトリ)
#   ├── <自作>/            <- Nix 管理 (store への symlink)
#   ├── herdr/             <- Nix 管理 (herdr パッケージの中への symlink。下記)
#   ├── hc/                <- Nix 管理 (hc --skill から build した dir への symlink。下記)
#   └── <private>/         <- claude-skills の作業クローンへの symlink
#                             (scripts/bootstrap-claude-skills.sh が張る)
#
# ## 追加方法
#
# 対応するディレクトリに置くだけ。下の readDir が自動で拾うので、この .nix を
# 編集する必要はない。README.md だけは配置対象から除外している。
#
# ## 管理しないもの
#
#   settings.json  : Claude Code が書き換える (権限の「常に許可」など)。
#                    store 管理にすると書けなくなる。ここにしか書けないもの
#                    (フック / statusLine の登録、git の設定・Bash tool の shell・plugin を
#                    https で取る印を渡す env、skill を隠す skillOverrides、footer のリンクの
#                    footerLinksRegexes)
#                    は scripts/bootstrap-claude-*.sh がマシンごとに注入する。
#                    skillOverrides・env・footerLinksRegexes は望む値を
#                    ~/.local/state/dotfiles/claude-skill-overrides.json /
#                    claude-env.json / claude-footer-links.json に Nix が置き (下記)、
#                    script はそれを写すだけにしている
#   plugins/       : 実行時に取得・更新される
#   claude-skills/ : private リポジトリなので public な flake.lock に載せられず、
#                    載せると CI の nix flake check も fetch できずに落ちる。
#                    scripts/bootstrap-claude-skills.sh が作業クローンへ
#                    symlink を張る。詳細は nix/README.md
#   ~/.claude-<名前>/ : 下の claude-<名前> コマンドが使う dir。中身の symlink と plugin は
#                    scripts/bootstrap-claude-accounts.sh が用意する (次節)
#   ~/.config/claude-accounts/ : claude-account add で足したアカウントの登録 (accounts.json) と token のファイル
#                    (<名前>.env)。マシンごとに claude-account が書く (次節)
#
# ## Notion へ書く skill の宛先 (claude-notion.json)
#
# dotfiles.claude.notion.{profile,routes,override} を ~/.local/state/dotfiles/claude-notion.json に
# 書き出す。値の中身 (workspace・ページ・DB の id) は private の claude-skills
# (skills/pjp-notion-profile/profiles.toml) が持ち、その resolver がこの JSON と重ねる。
#
# dotfiles.claude.notion.tokens (このマシンで API キーを使うプロファイルと、その種類) は別のファイル
# ~/.local/state/dotfiles/notion-tokens.json に書き出す (古い resolver が知らないキーで止まらないため)。値 (token) は
# 持たない。値は ~/.config/pjp/env の PJP_NOTION_TOKEN_<名前> にユーザーが入れる (dotfiles-private の ADR 112)。
#
# ## ログインアカウントを分ける (claude-personal / claude-work と claude-account)
#
# `claude-<名前>` は CLAUDE_CONFIG_DIR=~/.claude-<名前> で claude を起動するコマンド。
# 分けるのはログインだけで、~/.claude-<名前>/ は CLAUDE.md・settings.json・projects を
# ~/.claude への symlink で共有し、skills/ などは中身をリンクで写す。実体で持つのは
# ログイン (.credentials.json・.claude.json)・plugins/ と、Claude Code が実行中に書くもの
# (history.jsonl・sessions/ など)。素の `claude` と ~/.claude は今まで通り。
#
# リンクを home.file で張らないのは、store を経由する 2 段のリンクになり、Claude Code が
# settings.json へ書けなくなるため (readlink を 1 回しか辿らない)。経緯は
# dotfiles-private の docs/adr/009_claude_account_config_dirs_* を参照。
#
# 既定のアカウントの一覧は下の accounts にだけ書く。コマンドと、bootstrap と claude-selector が読む
# ~/.local/state/dotfiles/claude-accounts.json の両方がここから作られる。
#
# コマンドは pkgs/claude-account の 1 本の script で、呼ばれた名前で振り分ける: claude-account はアカウントを足す・消す・確かめる
# 管理のコマンド、claude-<名前> は launcher。既定の claude-<名前> は package の中の link で、claude-account add で足したアカウント
# (subscription か、claude setup-token の token で動く token) の launcher は ~/.local/bin/claude-<名前> から profile の bin の
# claude-account への link (package は後から足せないため)。dotfiles-private の docs/adr/082_claude_token_accounts_* を参照。
#
# ## claude の token の置き場の宣言と、素の claude を token で起こす wrapper (dotfiles.claude.tokens)
#
# dotfiles.claude.tokens (このホストのどのアカウントに、どの claude setup-token の token を置いたか。値は持たない) を
# ~/.local/state/dotfiles/claude-tokens.json に書き出す (宣言が無くても {"accounts":{}})。claude-account audit がこれと、このホストの
# 登録・token のファイル・set-token の時刻の控えを並べる。中身の形と assertions は lib/claude-tokens.nix。
#
# 素の claude (名前 default) を宣言したホストでは、素の claude が ~/.config/claude-accounts/default.env の token で起きる (~/.claude の
# まま。CLAUDE_CONFIG_DIR は付けない)。claude-account の script を ~/.local/share/claude-account/bin/claude (wrapper) として置き、
#   - login の環境 (hc の core・hc exec。子を立てる pjp child の command -v claude も) の PATH の頭 (home.sessionPath の先頭)
#   - 対話のシェル (fish・bash) の PATH の頭。mise activate が claude の install の場所を前に足すので、その後に置き直す (mise の
#     activate_aggressive は既定の false で、activate の後に前へ足した dir は前に残る)
# に足す。wrapper は CLAUDE_CONFIG_DIR を付けて起こされたら (claude-<名前> の launcher・T3 Code・bootstrap) 何もせずに本物の claude を
# 起こす。dotfiles-private の docs/adr/123_claude_token_watch_* を参照。
#
# ## Claude Code を入れるホストだけ (dotfiles.claude.enable)
#
# ここで置くものは、dotfiles.claude.enable のホスト (既定はグループ all だけ on) にだけ置く。false のホスト (Claude Code を
# 足していない minimum のホストなど) には ~/.claude も claude-<名前> のコマンドも置かず、setup は bootstrap-claude-* を飛ばし、mise の claude を入れない。
# ただし git-via-gh.json (gitViaGh.enable の値) は Claude Code によらず置く (setup の取得と fetch 系の abbr / alias が読む)。
# herdr の skill は herdr も入れるホスト (dotfiles.herdr.enable) だけ。hc の skill は herdr-core も入れるホスト
# (dotfiles.herdrCore.enable) だけ。
{
  config,
  lib,
  pkgs,
  ...
}:

let
  claudeRoot = ../../files/claude;
  agentsRoot = ../../files/agents;
  agentRender = import ../../lib/agent-render.nix { inherit lib; };
  cfg = config.dotfiles.claude;

  # ハブと子の土台の skill (lib/groups.nix の skills の表にある skill。dotfiles-private の ADR 124)。表の道具 (Linux は herdrCore) が
  # off のホストには置かない。agent-skills-private (旧 claude-skills) を使うホストでは ~/.claude/skills/ に配置せず、
  # 名前と store のパスを claude-base-skills.tsv に書く (配置は scripts/bootstrap-claude-skills.sh)。
  groups = import ../../lib/groups.nix;
  gatedSkills = builtins.attrNames groups.skills;
  baseSkills = builtins.filter (groups.linuxSkillOn config.dotfiles) gatedSkills;
  skillsDir = claudeRoot + "/skills";
  publicSkillNames = builtins.attrNames (
    lib.filterAttrs (
      name: ty: ty == "directory" && name != "README.md" && !(builtins.elem name gatedSkills)
    ) (builtins.readDir skillsDir)
  );
  claudeBaseSkills = builtins.filter (
    name: agentRender.supportsTarget "claude" (builtins.readFile (skillsDir + "/${name}/SKILL.md"))
  ) baseSkills;

  # このマシンの cc-pages の port (null なら cc-pages の既定の 7777。home/modules/cc-pages.nix は config.toml を置かない)。
  # footer の cc-page の規則 (claude-footer-links.json) と status line の 📄top (statusline-command.sh) の @ccPagesPort@ を埋める
  ccPagesPort = if config.dotfiles.ccPages.port == null then 7777 else config.dotfiles.ccPages.port;
  fillCcPagesPort =
    file:
    builtins.replaceStrings [ "@ccPagesPort@" ] [ (toString ccPagesPort) ] (builtins.readFile file);

  # Claude のセッション (Bash tool) にだけ渡す git の設定。1 組が
  # GIT_CONFIG_KEY_<n> / GIT_CONFIG_VALUE_<n> の 1 対になる (並びもこのまま)。
  #
  #   gitConfigBase  いつも入れる。commit / tag を無署名にする (1Password の
  #                  承認ダイアログで止まるため)
  #   gitConfigGh    gitViaGh.enable のときだけ入れる。GitHub の ssh の URL を
  #                  https に読み替え、資格情報を gh の token から取る。中身は
  #                  lib/git-via-gh.nix で、自分のターミナルの git gh (pkgs/git-gh) も同じ組を使う
  gitConfigBase = [
    {
      k = "commit.gpgsign";
      v = "false";
    }
    {
      k = "tag.gpgsign";
      v = "false";
    }
  ];
  gitConfigGh = import ../../lib/git-via-gh.nix;

  # Claude Code の Bash tool を動かす shell (settings.json の env の CLAUDE_CODE_SHELL。TKT-192)。
  #
  # 指定が無いと Claude Code は、$SHELL が bash / zsh ならそれを、それ以外 (ログインシェルの fish)
  # なら zsh を先に探して使う。zsh の入ったマシンでは Bash tool が zsh で動き、Claude が書く
  # bash の script やテストと食い違う (glob が合わないと zsh は nomatch で止まる、など) ので bash にする。
  #
  # 値は home-manager の profile の bash。store のパスと違い、世代を切り替えても変わらないので、
  # flake.lock を上げても bootstrap を流し直す必要が無く、古い世代の GC でも消えない。
  # profile の置き場所とユーザー名は home-manager が決めるので、マシンが変わっても合う。
  # bash は programs.bash (modules/bash.nix) が profile に入れる (package の既定は bashInteractive)。
  # 値は bash か zsh を含まないと Claude Code に使われない (そのときは黙って zsh を探し直す)。
  claudeShell = "${config.home.profileDirectory}/bin/bash";

  # dir 名 (~/.claude-<名前>) とコマンド名に使う。bootstrap も同じ規則で弾くので、
  # 合わない名前を足したときはコマンドだけできて永遠に「未準備」になる前に、ここで止める。
  accounts =
    let
      # t3 は T3 Code の Claude が使うアカウント (~/.claude-t3。T3 の settings.json の homePath)。T3 Code を入れるホストだけ
      # (dotfiles.t3Code.enable。home/modules/t3-code.nix)
      names = [
        "personal"
        "work"
      ]
      ++ lib.optional config.dotfiles.t3Code.enable "t3";
      # account・selector は管理のコマンド (claude-account) と claude-selector の名前なので使わない
      valid =
        n:
        builtins.match "[a-z0-9][a-z0-9_-]*" n != null
        && !(builtins.elem n [
          "account"
          "selector"
        ]);
    in
    assert lib.assertMsg (builtins.all valid names)
      "claude.nix: accounts の名前は英小文字・数字・- と _ だけにし、account・selector は使わない (${builtins.toJSON names})";
    names;

  # claude-account と既定の claude-<名前> (pkgs/claude-account)。シェル関数ではなく PATH に置くので、bash と fish の両方から、
  # シェルを通さずに起動するもの (herdr や IDE の設定・hc exec など) からも呼べる。add が張る link の先は profile の bin
  # (世代を切り替えても変わらず、古い世代の GC でも消えない。CLAUDE_CODE_SHELL と同じ考え)。
  claudeAccount = pkgs.callPackage ../../pkgs/claude-account {
    defaults = accounts;
    profileBin = "${config.home.profileDirectory}/bin";
    inherit bareToken bareBinRel;
  };

  # claude の token の置き場の宣言 (tokens) から、claude-tokens.json の中身と、宣言を確かめる assertions を作る
  claudeTokens = import ../../lib/claude-tokens.nix { inherit lib; };
  # 素の claude (default) を宣言したか。宣言したホストでは、素の claude を token で起こす wrapper を置く
  bareToken = claudeTokens.hasBare cfg.tokens;
  # wrapper を置く dir (家からの相対。claude-account の script も同じ値で wrapper を見分ける)
  bareBinRel = ".local/share/claude-account/bin";
  # 対話のシェルで PATH の頭に置き直す行 (mise activate の後)
  bareFishInit = ''
    # 素の claude を token で起こす wrapper を、mise の claude より先に引く (home/modules/claude.nix。dotfiles.claude.tokens.default)
    set -gx PATH "$HOME/${bareBinRel}" (string match -v -- "$HOME/${bareBinRel}" $PATH)
  '';
  bareBashInit = ''
    # 素の claude を token で起こす wrapper を、mise の claude より先に引く (home/modules/claude.nix。dotfiles.claude.tokens.default)
    _claude_bare_bin="$HOME/${bareBinRel}"
    _claude_bare_path=":$PATH:"
    _claude_bare_path=''${_claude_bare_path//":$_claude_bare_bin:"/":"}
    _claude_bare_path=''${_claude_bare_path#:}
    _claude_bare_path=''${_claude_bare_path%:}
    export PATH="$_claude_bare_bin''${_claude_bare_path:+:$_claude_bare_path}"
    unset _claude_bare_bin _claude_bare_path
  '';

  # claude のアカウント (素の claude と上の claude-<名前>) と option を矢印キーで選んで起こす claude-selector (pkgs/claude-selector。
  # 略語 cs は modules/fish.nix の abbr・modules/bash.nix の alias)。既定のアカウントは下の claude-accounts.json から読む
  claudeSelector = pkgs.callPackage ../../pkgs/claude-selector { };

  # <kind> 直下のエントリを 1 つずつ ~/.claude/<kind>/ へ配置する。
  #
  # ファイルとディレクトリの両方を対象にしている。用途が種類ごとに違うため:
  #   skills   ... ディレクトリ (SKILL.md + scripts/ などの補助ファイル)
  #   agents   ... *.md ファイル
  #   commands ... *.md ファイル。サブディレクトリで名前空間を切ることもできる
  linkEntries =
    kind:
    let
      dir = claudeRoot + "/${kind}";
      # ハブと子の土台の skill は下の home.file で張り分ける (上の gatedSkills)
      entries = lib.filterAttrs (
        name: _type: name != "README.md" && !(kind == "skills" && builtins.elem name gatedSkills)
      ) (builtins.readDir dir);
    in
    lib.mapAttrs' (
      name: _type:
      lib.nameValuePair ".claude/${kind}/${name}" {
        source = dir + "/${name}";
      }
    ) entries;

  # Notion の API キーを使うプロファイルの宣言 (notion.tokens) から、notion-tokens.json の中身と、宣言を確かめる assertions を作る
  notionTokens = import ../../lib/notion-tokens.nix { inherit lib; };

  # hc (herdr-core) の agent skill。home/modules/herdr-core.nix が入れるのと同じ package の `hc --skill` から作る
  # (pkgs/herdr-core/claude-skill.nix)。herdrCore.enable でないホスト (macOS) では評価しない (package が Linux だけ)
  hcSkill = pkgs.callPackage ../../pkgs/herdr-core/claude-skill.nix {
    herdr-core = pkgs.callPackage ../../pkgs/herdr-core { };
  };
in

lib.mkMerge [
  # gitViaGh.enable の値。setup が GitHub から取るとき (bootstrap の clone / 取得と、本体の更新の fetch) に
  # nix/scripts/ の git_github が読み、true なら gh の資格情報を先に試す (TKT-221)。setup.sh は Nix より
  # 前にも走るので、jq を使わずに読める形 ({"enable":true} / {"enable":false}) にし、値によらず必ず書く。
  # Claude Code を入れないホストでも setup が読むので、下の claude.enable の条件の外に置く。
  {
    home.file.".local/state/dotfiles/git-via-gh.json".text =
      builtins.toJSON { enable = cfg.gitViaGh.enable; } + "\n";
  }

  (lib.mkIf cfg.enable {
    # CLAUDE_CODE_SHELL は profile の bin/bash を指す。programs.bash が profile に bash を入れない
    # 設定では指す先が無くなり、Claude Code は黙って zsh を探し直すので、評価で止める。
    assertions = [
      {
        assertion = config.programs.bash.enable && config.programs.bash.package != null;
        message = ''
          claude.nix: Claude Code の Bash tool の shell (CLAUDE_CODE_SHELL) は profile の bash
          (${claudeShell}) を指します。programs.bash.enable を true のままにし、
          programs.bash.package を null にしないでください (既定は bashInteractive)。
        '';
      }
    ]
    # notion.tokens の名前の形・同じ変数になる名前・item の形 (値を書けないように。止めるときの文に書いた字を出さない)
    ++ notionTokens.assertions cfg.notion.tokens
    # tokens の名前・label・item の形 (同じわけ)
    ++ claudeTokens.assertions cfg.tokens;

    # Dev Tracker を使うのに Notion の宛先の既定 (profile) を選んでいないマシンでは、規則に当たらない
    # repo と repo の外で ticket.sh が「宛先が決まらない」で止まる。どの経路の switch でも気付けるよう、
    # 評価時に警告を出す (option の値しか見ないので、宛先のキーの意味には立ち入らない)。
    warnings = lib.optional (cfg.devTracker.enable && cfg.notion.profile == null) ''
      dotfiles.claude.notion.profile が未設定です (Dev Tracker (dotfiles.claude.devTracker.enable) が on のマシン。設定グループ all では既定で on)。
      規則 (routes) に当たらない repo と repo の外で、Notion へ書く skill (pjp-dev-tracker など) が止まります。
      このホストの mkHome (dotfiles-private に登録したファイルか、~/dotfiles/flake.nix に足した tmp) に
      claude.notion.profile = "personal"; (か "work") を書いて switch してください
      (nix/README.md「Notion の宛先を host ごとに選ぶ」)。
    '';

    home.packages = [
      claudeAccount
      claudeSelector
    ];

    home.file = lib.mkMerge [
      # 全セッションで読まれるユーザーレベルの指示。
      # 常時トークンを消費するので最小限に留め、詳しい手順は下のフックに持たせている。
      #
      # 「タスク管理」の節 (pjp-dev-tracker skill を使えという指示) は
      # INSTRUCTIONS.dev-tracker.md に分けてあり、dotfiles.claude.devTracker.enable の
      # マシンでだけ末尾に連結する。skill を隠したマシンに節だけが残ると、Claude が
      # 無い skill を探しに行ったり、skillOverrides を外そうとしたりするため。
      #
      # 連結は「常時部分 (末尾は改行 1 つ) + 空行 + 節」で、enable = true の出力は
      # 分割前の CLAUDE.md とバイト単位で同じになる (verify: git show main:… と diff)。
      {
        ".claude/CLAUDE.md".text = agentRender.composeInstructions {
          target = "claude";
          headFile = agentsRoot + "/head/linux-claude.md";
          commonFile = agentsRoot + "/INSTRUCTIONS.md";
          devTrackerFile =
            if cfg.devTracker.enable then agentsRoot + "/INSTRUCTIONS.dev-tracker.md" else null;
        };
      }

      # Claude Code の skillOverrides へ流す値。
      #
      # skill の見え方 (自動起動するか / 一覧に出るか) は ~/.claude/settings.json の
      # skillOverrides でしか変えられず、そのファイルは Claude Code 自身が書き換える
      # ので Nix 管理下に置けない (フックの登録と同じ事情)。そこで望む値だけを
      # store に置き、nix/scripts/bootstrap-claude-skill-overrides.sh が settings.json へ
      # merge する。置き場は windows-files.json などと同じ ~/.local/state/dotfiles/。
      #
      # 中身は skillOverrides に merge する map そのもの。"on" は書かないのと同じだが、
      # この key は option が正だと settings.json 側からも読めるよう、enable = true
      # でも明示して書く。
      #
      # pjp-t3-hub (claude-skills の T3 Code のハブの skill) は、どのホストでもいつも "off"。
      # Windows の T3 Code の会話だけが、T3 の Launch arguments の --settings
      # (win/claude-code/t3/settings.json) で on にする。Linux の会話と herdr-app の会話には出さない。
      # Windows の runner の claude-skill-overrides も同じ key と値を書く。
      {
        ".local/state/dotfiles/claude-skill-overrides.json".text =
          builtins.toJSON {
            "pjp-dev-tracker" = if cfg.devTracker.enable then "on" else "off";
            "pjp-t3-hub" = "off";
          }
          + "\n";
      }

      # claude-<名前> のアカウント一覧。bootstrap-claude-accounts.sh がこれを読んで
      # ~/.claude-<名前>/ を用意する。claude-selector も既定のアカウントの並びとして読む。
      # 置き場は skill-overrides と同じ ~/.local/state/dotfiles/。
      {
        ".local/state/dotfiles/claude-accounts.json".text = builtins.toJSON accounts + "\n";
      }

      # Claude のセッションに渡す env (settings.json の env)。git の設定 (GIT_CONFIG_*) と、
      # Bash tool の shell (CLAUDE_CODE_SHELL) と、plugin を https で取る印 (CLAUDE_CODE_PLUGIN_PREFER_HTTPS)。
      #
      # env も settings.json にしか書けないので、skill-overrides と同じく望む値だけを置き、
      # nix/scripts/bootstrap-claude-env.sh が写す。
      #
      #   managed      bootstrap が面倒を見る git のキー。env にあるこのキーの組はいったん全部外し、
      #                gitConfig を足し直す。gitViaGh.enable を false にしたとき HTTPS の組が
      #                消えるよう、option の値によらず両方の組のキーを載せる。
      #                使わなくなったキーも、ここからは外さずに残す (外すと settings.json に
      #                組が残り続ける)
      #   gitConfig    入れる組
      #   managedVars  bootstrap が面倒を見る env の名前 (GIT_CONFIG_* 以外)。vars に無い名前は
      #                env から消す。managed と同じく、使わなくなった名前もここからは外さない
      #   vars         入れる env (名前 → 値)
      #
      # CLAUDE_CODE_PLUGIN_PREFER_HTTPS は gitViaGh.enable のときだけ vars に入れる (managedVars には
      # いつも載せ、false にしたとき env から消えるようにする)。Claude Code は source が GitHub
      # (owner/repo の形) の marketplace と plugin を git で取る前に、ssh -T git@github.com で鍵が通るかを
      # 確かめる (plugin の自動更新では会話ごとに 1 回、最初の発言から最大 10 分のどこか)。WSL ではその ssh が
      # ssh.exe を通るので、1Password の承認が出る。clone と fetch は gitConfigGh (insteadOf と gh の helper) で
      # すでに https と gh の token を通っている (settings.json の env は Claude Code 自身が打つ git にも届く)。
      # git を通らない確認だけが ssh を直に打つ。この env があると確認を飛ばして最初から https の URL で取るので、
      # 取れる repo (private も) は変わらず、承認だけが出なくなる。https で取れなくても ssh には切り替えない。
      # helper が gh なのは gitViaGh.enable のときだけなので、同じ option に結ぶ
      {
        ".local/state/dotfiles/claude-env.json".text =
          builtins.toJSON {
            managed = lib.unique (map (p: p.k) (gitConfigBase ++ gitConfigGh));
            gitConfig = gitConfigBase ++ lib.optionals cfg.gitViaGh.enable gitConfigGh;
            managedVars = [
              "CLAUDE_CODE_SHELL"
              "CLAUDE_CODE_PLUGIN_PREFER_HTTPS"
            ];
            vars = {
              CLAUDE_CODE_SHELL = claudeShell;
            }
            // lib.optionalAttrs cfg.gitViaGh.enable {
              CLAUDE_CODE_PLUGIN_PREFER_HTTPS = "1";
            };
          }
          + "\n";
      }

      # footer のリンク (settings.json の footerLinksRegexes)。会話に出た Dev Tracker の
      # チケット・PR と cc-page のページを、Claude Code の footer にクリックできるバッジとして並べる。
      #
      # これも settings.json にしか書けないので、skill-overrides と同じく望む値だけを置き、
      # nix/scripts/bootstrap-claude-footer-links.sh が写す。値は option にせず files/claude/footer-links.json に
      # 書き、cc-page の規則の @ccPagesPort@ だけをこのマシンの cc-pages の port で埋める。規則の url は
      # 固定の origin (port を含む) で書くしかなく、port は dotfiles.ccPages.port でマシンごとに変わるため (上の ccPagesPort)。
      {
        ".local/state/dotfiles/claude-footer-links.json".text = fillCcPagesPort (
          claudeRoot + "/footer-links.json"
        );
      }

      # Notion へ書く skill の宛先 (プロファイル名と、このマシンだけの規則と上書き)。
      #
      # null / 空でも必ず書く。ファイルが無いのは「dotfiles が古い」、profile が null
      # なのは「このマシンで選んでいない」と、resolver が見分けて案内を出せるように。
      {
        ".local/state/dotfiles/claude-notion.json".text =
          builtins.toJSON {
            inherit (cfg.notion) profile routes override;
          }
          + "\n";
      }

      # Notion の API キーを使うプロファイルと、その種類の宣言 (notion.tokens)。
      #
      # claude-notion.json とは別のファイルにする (古い resolver が知らないキーで止まらないため)。宣言が無くても
      # {"tokens":{}} を書く。ファイルが無いのは「dotfiles が古い」と、読み手が見分けられるように。読むのは setup の
      # bootstrap-notion-tokens.sh (~/.config/pjp/env に変数の行があるかと権限を、値を出さずに見て知らせる) と、
      # claude-skills の棚卸しの skill。値 (token) は持たない (dotfiles-private の ADR 112)。中身の形は lib/notion-tokens.nix:
      #
      #   {"tokens": {"personal": {"kind": "integration", "item": null, "var": "PJP_NOTION_TOKEN_PERSONAL"}}}
      {
        ".local/state/dotfiles/notion-tokens.json".text = notionTokens.stateText cfg.notion.tokens;
      }

      # claude の token の置き場の宣言 (tokens)。宣言が無くても {"accounts":{}} を書く (ファイルが無いのは「dotfiles が古い」と、
      # claude-account audit が見分けられるように)。値 (token) は持たない (dotfiles-private の ADR 123)。中身の形は lib/claude-tokens.nix:
      #
      #   {"accounts": {"alt": {"item": null, "label": "alt"}}}
      {
        ".local/state/dotfiles/claude-tokens.json".text = claudeTokens.stateText cfg.tokens;
      }

      # 素の claude を token で起こす wrapper (default を宣言したホストだけ)。claude-account の script への link で、呼ばれた名前 (claude) で
      # wrapper として動く。package に入れないわけは pkgs/claude-account/default.nix
      (lib.mkIf bareToken {
        "${bareBinRel}/claude".source = "${claudeAccount}/bin/claude-account";
      })

      # 解説動画を答えを待たずに作り始めるか (videoOffer.autoStart.enable。ADR 023)。
      #
      # claude-notion.json と同じく、claude-skills の skill (pjp-video-explainer-offer) に option の値を
      # 渡す置き場で、下の hook も読む。どちらも autoStart が真偽値の true のときだけ作り始め、
      # false・ファイルが無い・壊れているときは作る前に聞く。false でも必ず書く。
      {
        ".local/state/dotfiles/claude-video-offer.json".text =
          builtins.toJSON {
            autoStart = cfg.videoOffer.autoStart.enable;
          }
          + "\n";
      }

      # 重い処理の資源の上限の割合 (heavyJobs.limitPercent。ADR 043)。
      #
      # claude-video-offer.json と同じく、claude-skills に option の値を渡す置き場。skill pjp-heavy-jobs の
      # scripts/limit.sh が limitPercent の割合で systemd の user slice pjp-heavy.slice に CPU とメモリの
      # 上限を付け、包んだ重い処理をその中で流す。ファイルが無い・読めないときは 70 で縛る。既定のままでも必ず書く。
      {
        ".local/state/dotfiles/claude-heavy-jobs.json".text =
          builtins.toJSON {
            inherit (cfg.heavyJobs) limitPercent;
          }
          + "\n";
      }

      # PreToolUse フック。Nix 管理パスを編集しようとしたときだけ介入する。
      #
      # フックの **登録** は ~/.claude/settings.json に書く必要があるが、
      # そのファイルは Claude Code 自身が書き換える (権限の「常に許可」など) ため
      # Nix 管理下に置けない。スクリプトだけを配置し、登録はマシンごとに手で行う。
      # 手順は scripts/bootstrap-claude-hook.sh と nix/README.md を参照。
      {
        ".claude/hooks/nix-managed-guard.sh" = {
          source = claudeRoot + "/hooks/nix-managed-guard.sh";
          executable = true;
        };
      }

      # PostToolUse フック。設計の書き出し (タグ「設計」の cc-page・spec・ADR) と PR の作成を
      # 見つけ、解説動画を作るかを聞くよう Claude に知らせる (上の claude-video-offer.json の
      # autoStart が true なら、答えを待たずに短尺を作り始めるよう知らせる)。作るかどうかを決める
      # skill (pjp-video-explainer-offer) は private な claude-skills にあり、無いマシンと、
      # settings.json の skillOverrides で skill を止めたマシンでは黙る。
      # 登録は上のガードと同じく scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/video-offer-nudge.sh" = {
          source = claudeRoot + "/hooks/video-offer-nudge.sh";
          executable = true;
        };
      }

      # PostToolUse フック。superpowers の 4 つの skill (brainstorming・writing-plans・
      # using-git-worktrees・finishing-a-development-branch) を読んだ直後に、確認を挟まずに
      # PR まで走り切るよう Claude に念を押す。正本は CLAUDE.md の「方針を承認したら PR まで
      # 走り切る」節 (ADR 019)。登録は上と同じく scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/run-through-nudge.sh" = {
          source = claudeRoot + "/hooks/run-through-nudge.sh";
          executable = true;
        };
      }

      # PreToolUse・PostToolUse・PostToolUseFailure フック (matcher Bash)。SSH agent (1Password) を使うコマンドを
      # 打つ前に、会話の画面と herdr の通知で「どこから・何を・承認の画面はどの接続の端末に出るか」を知らせ、
      # 断られたら打ち直さずに選択肢の問いを出すよう Claude に指示を足す (ADR 029)。登録は上と同じく
      # scripts/bootstrap-claude-hook.sh。
      #
      # 中で ssh を打つ道具 (sshAgentNotice.extraCommands) は claude-ssh-agent-notice.json に置き、hook が読む。
      # 空でも必ず書く (hook は無いときも組み込みの一覧で動く)。
      {
        ".claude/hooks/ssh-agent-notice.sh" = {
          source = claudeRoot + "/hooks/ssh-agent-notice.sh";
          executable = true;
        };
        ".local/state/dotfiles/claude-ssh-agent-notice.json".text =
          builtins.toJSON {
            inherit (cfg.sshAgentNotice) extraCommands;
          }
          + "\n";
      }

      # PreToolUse フック (matcher Bash)。public な repo へ、ほかの repo の issue・PR・commit への参照を書く
      # git push と gh pr create などを打つ前に止め、どこか・どう直すかを Claude に返す (ADR 033。参照先の
      # timeline に付く跡は消せない)。option は持たない (マシンごとに変える値が無い)。登録は上と同じく
      # scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/xref-guard.sh" = {
          source = claudeRoot + "/hooks/xref-guard.sh";
          executable = true;
        };
      }

      # PreToolUse フック (matcher Bash)。venv・project の外 (system・user の環境) へ入れる install (pip install・npm install -g・
      # apt install・brew install など) と、terraform・tofu・terragrunt で実物 (資源か state) を変える操作 (apply・destroy など) を、
      # 打つ前に止めて代わりの手を Claude に返す (claude-skills の docs/superpowers/specs/2026-11-13-lang-prefs-pack-design.md の §3.5)。
      # IaC の分だけ iacGuard.enable で外せ、その値を claude-iac-guard.json に置いて hook が読む (無い・壊れているときは止める。
      # false でも必ず書く)。登録は上と同じく scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/install-iac-guard.sh" = {
          source = claudeRoot + "/hooks/install-iac-guard.sh";
          executable = true;
        };
        ".local/state/dotfiles/claude-iac-guard.json".text =
          builtins.toJSON {
            enable = cfg.iacGuard.enable;
          }
          + "\n";
      }

      # PreToolUse フック (matcher Write|Edit|MultiEdit|NotebookEdit)。public な dotfiles の docs/ に書こうとしたら止め、
      # 設計の文書の置き場 (private な dotfiles-private の docs/) を Claude に返す (dotfiles-private の ADR 035。決まりの
      # 正本は repo の直下の CLAUDE.md)。止める repo の表は hook の中に持つので option は無い。登録は上と同じく
      # scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/docs-guard.sh" = {
          source = claudeRoot + "/hooks/docs-guard.sh";
          executable = true;
        };
      }

      # PostToolUse・PostToolUseFailure フック (matcher Bash)。gh pr create が assignee を指定せずに PR を作ったら、
      # gh の認証ユーザーを Assignees に付けて確かめるよう Claude に念を押す (ADR 039)。決まりの正本は同じ dotfiles の
      # skill pjp-gh-pr-create で、settings.json の skillOverrides でその skill を止めたマシンでは黙る (option は無い)。
      # 登録は上と同じく scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/pr-assignee-nudge.sh" = {
          source = claudeRoot + "/hooks/pr-assignee-nudge.sh";
          executable = true;
        };
      }

      # PreToolUse フック (matcher Bash)。project を作り始めるコマンド (cargo new・uv init・go mod init・npm init など) と依存を足す
      # コマンド (cargo add・uv add・pnpm add など) を打つときに、読む skill (pack lang の pjp-<言語>・pjp-dep-release-age) を 1 文で
      # Claude に知らせる。止めない。名指しする skill が無いマシンと、skillOverrides でその skill を止めたマシンでは黙る (option は
      # 無い)。設計は claude-skills の docs/superpowers/specs/2026-11-13-lang-prefs-pack-design.md の §3.6。登録は上と同じく
      # scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/lang-nudge.sh" = {
          source = claudeRoot + "/hooks/lang-nudge.sh";
          executable = true;
        };
      }

      # PreToolUse・PostToolUse・PostToolUseFailure フック (matcher Bash)。WSL の op (pkgs/op-reason。理由が必須の 1Password CLI の
      # wrapper の自作の OSS) を守る: op.exe の直打ちを止めて op --reason … に直させ、op-reason の記録にこの会話の承認の拒否・
      # 時間切れがあれば、打ち直さずに選択肢の問いを出すよう Claude に指示を足す。どのマシンにも置き、op の wrapper が無いマシン
      # (claude-op-reason.json の enable が false。home/modules/op-reason.nix が書く) では黙る。登録は上と同じく
      # scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/op-reason-guard.sh" = {
          source = claudeRoot + "/hooks/op-reason-guard.sh";
          executable = true;
        };
      }

      # PreToolUse フック (matcher Bash と mcp__.*[Gg]ist.*)。gist やペースト共有のサービス (0x0.st・termbin など) へ上げる
      # コマンドと、gist を作る・書き換える MCP の tool を、打つ前にいつも止める (ADR 047。確かめずに外へ上げると private な
      # 中身も公開される)。通す口は作らず、上げたいときはユーザーが ! で自分で打つ。option は持たない (止めるサービスの
      # 一覧は hook の中に持つ)。登録は上と同じく scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/gist-guard.sh" = {
          source = claudeRoot + "/hooks/gist-guard.sh";
          executable = true;
        };
      }

      # Stop フック。会話に出たリンク (footer のバッジと同じ規則で拾う PR・チケット・cc-page) を、cc-pages の会話のトップページの
      # 「リンク」の節に全部残す (footer のバッジは 5 個までで、長い会話では押し出される)。入口の footer-links-archive.sh が
      # cc-pages・node の有無と CC_PAGES_DISABLE を見てから、隣の本体 footer-links-archive.mjs を PATH の node (mise のもの) で
      # 起こす。node は home の閉包に入れない (言語ランタイムは mise。nix から渡すと閉包の脆弱性スキャンに node が入る)。
      # option は持たず、どのホストにも置く (cc-pages を使わないマシンでは黙る)。登録は上と同じく scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/footer-links-archive.sh" = {
          source = claudeRoot + "/hooks/footer-links-archive.sh";
          executable = true;
        };
        ".claude/hooks/footer-links-archive.mjs".source = claudeRoot + "/hooks/footer-links-archive.mjs";
      }

      # statusLine のスクリプト。フックとまったく同じ事情で、**登録**だけが
      # settings.json 側に残る。手順は scripts/bootstrap-claude-statusline.sh。
      # 先頭の 📄top (cc-pages の会話のトップページへのリンク) の port は @ccPagesPort@ と書き、上の ccPagesPort で埋める。
      #
      # 既存マシンには /statusline が書いた実ファイルが在る。home-manager は
      # 自分が作ったのではないファイルを消さないので、初回の switch は
      # "would be clobbered" で止まる。退避するか消してから switch する。
      {
        ".claude/statusline-command.sh" = {
          text = fillCcPagesPort (claudeRoot + "/statusline-command.sh");
          executable = true;
        };
      }

      # パッケージが同梱する agent skill。今は herdr だけ。
      #
      # nixpkgs の installAgentSkills は skill を $out/share/skills/<pname>/<skill>/ に
      # 入れるだけで、Claude Code はそこを探さない。使うものを 1 つずつ ~/.claude/skills/ へ
      # 張る (nixpkgs manual の installAgentSkills の節が勧める形)。
      #
      # home.packages の herdr (modules/agent-link.nix が包んだもの) の中身と同じ pkgs.herdr を指すので、skill の
      # 版は CLI と揃い、flake.lock を上げれば一緒に上がる。公式の手順
      # (npx skills add herdrdev/herdr --skill herdr -g) は打った日の master を取り、
      # 宣言的でもないので使わない。名前は公式どおり herdr (pjp- は自作の印)。
      #
      # 張る元が無くても home-manager は切れた symlink を黙って作る。nixpkgs が置き場所を
      # 変えたら tests/claude-herdr-skill.nix (flake の checks) で落ちる。
      #
      # herdr を入れないホスト (dotfiles.herdr.enable が false。客先で Claude Code だけ許可が出た PC など) には張らない
      # (無い CLI の skill になり、pkgs.herdr を閉包に入れることにもなる)。
      (lib.mkIf config.dotfiles.herdr.enable {
        ".claude/skills/herdr".source = "${pkgs.herdr}/share/skills/herdr/herdr";
      })

      # hc (herdr-core) の skill。herdr-core のパッケージは skill を同梱せず、`hc --skill` が手引きを出すので、build の中で
      # それに frontmatter を足した SKILL.md を作って張る (pkgs/herdr-core/claude-skill.nix。中身は home.packages の hc と同じ版で、
      # releases.json を上げれば作り直る)。名前は公式の CLI の名前どおり hc。herdr-core を入れないホスト (dotfiles.herdrCore.enable が
      # false。macOS・客先の PC など) には張らない。確かめるのは tests/claude-hc-skill.nix (flake の checks)
      (lib.mkIf config.dotfiles.herdrCore.enable {
        ".claude/skills/hc".source = hcSkill;
      })

      (agentRender.buildPublicSkills {
        target = "claude";
        destPrefix = ".claude/skills";
        inherit skillsDir;
        names = publicSkillNames;
      })
      (linkEntries "agents")
      (linkEntries "commands")

      # ハブと子の土台の skill (上の gatedSkills・claudeBaseSkills)。agent-skills-private を使わないホストは、ここで配置する
      (lib.mkIf (!cfg.privateSkills.enable) (
        agentRender.buildPublicSkills {
          target = "claude";
          destPrefix = ".claude/skills";
          inherit skillsDir;
          names = claudeBaseSkills;
        }
      ))
      # agent-skills-private を使うホストは、名前と store のパスを書くだけにする (配置は bootstrap-claude-skills.sh。表が空でも書き、外した
      # 名前の土台の skill を外させる)。確かめるのは tests/claude-hub-skills.nix (flake の checks)
      (lib.mkIf cfg.privateSkills.enable {
        ".local/state/dotfiles/claude-base-skills.tsv".text = lib.concatMapStrings (
          name: "${name}\t${skillsDir + "/${name}"}\n"
        ) claudeBaseSkills;
      })
    ];
  })

  # 素の claude を token で起こす wrapper の dir を PATH の頭に足す (default を宣言したホストだけ)。login の環境 (hc の core・hc exec) は
  # home.sessionPath の先頭で、対話のシェルは mise activate の後 (順番 2000。mise の activate は既定の順番) に置き直す
  (lib.mkIf (cfg.enable && bareToken) {
    home.sessionPath = lib.mkBefore [ "$HOME/${bareBinRel}" ];
    programs.fish.interactiveShellInit = lib.mkOrder 2000 bareFishInit;
    programs.bash.initExtra = lib.mkOrder 2000 bareBashInit;
  })
]
