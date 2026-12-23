# Claude Code の設定。
#
# nix/files/claude/ 配下を ~/.claude/ へ配置する。
#
#   files/agents/head/linux-claude.md + files/agents/INSTRUCTIONS.md -> ~/.claude/CLAUDE.md (全セッションで読まれる指示)
#   files/agents/INSTRUCTIONS.dev-tracker.md      「タスク管理」の節 (Dev Tracker 用)。
#   files/agents/INSTRUCTIONS.cc-pages-tracker.md 「タスク管理」の節 (Dev Tracker 無効かつ ccPages 有効の簡易タスク管理用)。
#                                                 どちらも条件に合うマシンでだけ CLAUDE.md の末尾に連結する (下記)
#
#   CLAUDE.md の最初の「## 」の行より前 (Nix 管理の話) は、Linux だけの冒頭。Windows の runner (claude-files) は
#   そこを win/claude-code/CLAUDE.windows.md に差し替え、最初の「## 」から後ろを写す。Linux と Windows の両方に
#   効かせたい指示は「## 」の節に書く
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
#                                     default (素の claude) を宣言すると、素の claude の wrapper も置く。既定のアカウント
#                                     (personal・work) を宣言すると、そのアカウントを token のアカウントにする。下記)
#   (op-reason-guard.sh が読む ~/.local/state/dotfiles/claude-op-reason.json は home/modules/op-reason.nix が書く)
#   files/claude/footer-links.json -> ~/.local/state/dotfiles/claude-footer-links.json
#                                     (settings.json の footerLinksRegexes に写す値。cc-page の規則の
#                                     port を dotfiles.ccPages.port で埋める。下記)
#   files/claude/model-settings.json -> ~/.local/state/dotfiles/claude-model-settings.json
#                                     (settings.json の modelSettings に足す、モデルごとの値。auto-compact の窓を 1M に
#                                     固定する autoCompactWindow。写すのは scripts/bootstrap-claude-model-settings.sh。下記)
#   files/claude/skills/<name>/ -> ~/.claude/skills/<name>  (ディレクトリ単位)
#                                     (どの環境でも使える公開の skill は public な agent-skills にあり、setup の
#                                     scripts/bootstrap-agent-skills.sh が clone から配る。ここでは配らない。下の「管理しないもの」)
#   files/claude/agents/<name>.md   -> ~/.claude/agents/<name>.md
#   files/claude/commands/<name>.md -> ~/.claude/commands/<name>.md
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
#                    https で取る印・feedback の送信を止める印を渡す env、skill を隠す skillOverrides、footer のリンクの
#                    footerLinksRegexes、モデルごとの値の modelSettings)
#                    は scripts/bootstrap-claude-*.sh がマシンごとに注入する。
#                    skillOverrides・env・footerLinksRegexes・modelSettings は望む値を
#                    ~/.local/state/dotfiles/claude-skill-overrides.json /
#                    claude-env.json / claude-footer-links.json / claude-model-settings.json に Nix が置き (下記)、
#                    script はそれを写すだけにしている
#   plugins/       : 実行時に取得・更新される
#   claude-skills/ : private リポジトリなので public な flake.lock に載せられず、
#                    載せると CI の nix flake check も fetch できずに落ちる。
#                    scripts/bootstrap-claude-skills.sh が作業クローンへ
#                    symlink を張る。詳細は nix/README.md
#   agent-skills の skill : public な pollenjp/agent-skills (Claude Code の plugin としても配る) にある。flake の入力にすると
#                    skill を直すたびに dotfiles の flake.lock を上げる PR が要るので、scripts/bootstrap-agent-skills.sh が
#                    作業クローンから、ここと同じ render で配る (dotfiles-private の
#                    docs/superpowers/specs/2026-12-08-agent-skills-plugin-design.md)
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
# 既定のアカウントの一覧は下の accounts にだけ書く。コマンドと、bootstrap と agent-selector が読む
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
#   - 対話のシェル (fish・bash) の PATH の頭。mise activate が道具の install の場所を前に足すので、その後に置き直す (mise の
#     activate_aggressive は既定の false で、activate の後に前へ足した dir は前に残る)。本物の claude (nix/pkgs/claude-code。profile の bin)
#     より先に引く
# に足す。wrapper は CLAUDE_CONFIG_DIR を付けて起こされたら (claude-<名前> の launcher・T3 Code・bootstrap) 何もせずに本物の claude を
# 起こす。dotfiles-private の docs/adr/123_claude_token_watch_* を参照。
#
# 既定のアカウント (personal・work) を宣言したホストでは、そのアカウントが token のアカウントになる (claude-<名前> が
# ~/.config/claude-accounts/<名前>.env の token で起きる。~/.claude-<名前> は今までどおり dotfiles が作る)。claude-account の package に
# tokenDefaults として渡し、launcher・list・check・set-token・audit が token として扱う。宣言の無いホストは今までどおり subscription
# (/login)。t3 (T3 Code の Claude のアカウント) は宣言できない: T3 Code は claude-t3 の launcher を通らずに ~/.claude-t3 で Claude を起こす
# ので、token が届かない (宣言すると assertions が止める)。dotfiles-private の docs/adr/136_default_account_token_* を参照。
#
# ## Claude Code を入れるホストだけ (dotfiles.claude.enable)
#
# ここで置くものは、dotfiles.claude.enable のホスト (既定はグループ all だけ on) にだけ置く。false のホスト (Claude Code を
# 足していない minimum のホストなど) には ~/.claude も claude-<名前> のコマンドも claude の package も置かず、setup は bootstrap-claude-* を飛ばす。
# ただし git-via-gh.json (gitViaGh.enable の値) は Claude Code によらず置く (setup の取得と fetch 系の abbr / alias が読む)。
# hc の skill は herdr-core も入れるホスト (dotfiles.herdrCore.enable) だけ。
{
  config,
  lib,
  pkgs,
  ...
}:

let
  claudeRoot = ../../files/claude;
  agentsRoot = ../../files/agents;
  agentRender = import ../../lib/agent-render.nix { inherit lib pkgs; };
  # skill と共通指示の <!-- @host: … --> を出し分けるホストの値 (pjp-render の --host。lib/agent-render.nix)
  renderHost = {
    onePassword = config.dotfiles.onePassword.enable;
    privateSkills = config.dotfiles.privateSkills.enable;
    devTracker = config.dotfiles.devTracker.enable;
  };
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

  # Dev Tracker が off かつ cc-pages が on のホストでは、cc-pages を簡易タスク管理として使う
  ccPagesTracker = !config.dotfiles.devTracker.enable && config.dotfiles.ccPages.enable;
  taskTracker =
    if config.dotfiles.devTracker.enable then
      "INSTRUCTIONS.dev-tracker.md"
    else if ccPagesTracker then
      "INSTRUCTIONS.cc-pages-tracker.md"
    else
      null;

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
  # シェルを通さずに起動するもの (IDE の設定・hc exec など) からも呼べる。add が張る link の先は profile の bin
  # (世代を切り替えても変わらず、古い世代の GC でも消えない。CLAUDE_CODE_SHELL と同じ考え)。
  claudeAccount = pkgs.callPackage ../../pkgs/claude-account {
    defaults = accounts;
    profileBin = "${config.home.profileDirectory}/bin";
    inherit
      tokenDefaults
      blockedDefaults
      bareToken
      bareBinRel
      ;
  };

  # claude の token の置き場の宣言 (tokens) から、claude-tokens.json の中身と、宣言を確かめる assertions を作る
  claudeTokens = import ../../lib/claude-tokens.nix { inherit lib; };
  # 素の claude (default) を宣言したか。宣言したホストでは、素の claude を token で起こす wrapper を置く
  bareToken = claudeTokens.hasBare cfg.tokens;
  # 既定のアカウントのうち、宣言で token のアカウントにできないもの。T3 Code の t3 は、T3 Code が claude-t3 の launcher を通らずに
  # ~/.claude-t3 で Claude を起こすので、token が届かない (宣言すると下の assertions が止める。claude-account の文も別の名前で足す手を出す)
  blockedDefaults = builtins.filter (n: n == "t3") accounts;
  # 既定のアカウントのうち、宣言したもの。このホストでは token のアカウントにする
  tokenDefaults = builtins.filter (
    n: !(builtins.elem n blockedDefaults) && claudeTokens.declares cfg.tokens n
  ) accounts;
  # wrapper を置く dir (家からの相対。claude-account の script も同じ値で wrapper を見分ける)
  bareBinRel = ".local/share/claude-account/bin";
  # 対話のシェルで PATH の頭に置き直す行 (mise activate の後)
  bareFishInit = ''
    # 素の claude を token で起こす wrapper を、本物の claude (と mise activate が前に足す dir) より先に引く (home/modules/claude.nix。dotfiles.claude.tokens.default)
    set -gx PATH "$HOME/${bareBinRel}" (string match -v -- "$HOME/${bareBinRel}" $PATH)
  '';
  bareBashInit = ''
    # 素の claude を token で起こす wrapper を、本物の claude (と mise activate が前に足す dir) より先に引く (home/modules/claude.nix。dotfiles.claude.tokens.default)
    _claude_bare_bin="$HOME/${bareBinRel}"
    _claude_bare_path=":$PATH:"
    _claude_bare_path=''${_claude_bare_path//":$_claude_bare_bin:"/":"}
    _claude_bare_path=''${_claude_bare_path#:}
    _claude_bare_path=''${_claude_bare_path%:}
    export PATH="$_claude_bare_bin''${_claude_bare_path:+:$_claude_bare_path}"
    unset _claude_bare_bin _claude_bare_path
  '';

  # 素の claude を token で起こす wrapper (default を宣言したホストだけ) は上の bareBinRel。
  # agent-selector (c・cs・claude-selector) は modules/agent-selector.nix が claude・agy・codex のいずれか有効なホストに入れる。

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

  # hc (herdr-core) の agent skill。home/modules/herdr-core.nix が入れるのと同じ package の `hc --skill` から作る
  # (pkgs/herdr-core/claude-skill.nix)。herdrCore.enable でないホスト (macOS) では評価しない (package が Linux だけ)
  hcSkill = pkgs.callPackage ../../pkgs/herdr-core/claude-skill.nix {
    herdr-core = pkgs.callPackage ../../pkgs/herdr-core { };
  };
in

lib.mkMerge [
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
    # tokens の名前・label・item の形 (値を書けないように。止めるときの文に書いた字を出さない)
    ++ claudeTokens.assertions cfg.tokens
    # T3 Code のホストの t3 は token のアカウントにできない (上の tokenDefaults)
    ++ [
      {
        assertion = !(builtins.any (claudeTokens.declares cfg.tokens) blockedDefaults);
        message = ''
          claude.nix: dotfiles.claude.tokens.t3 は宣言できません。T3 Code を入れるホストの t3 は T3 Code の Claude のアカウント (~/.claude-t3) で、
          T3 Code は claude-t3 の launcher を通らずに Claude を起こすので、token が届きません。token で動かすアカウントは、別の名前で
          claude-account add <名前> --mode token を打って足し、その名前を宣言してください。
        '';
      }
    ];

    home.packages = [
      claudeAccount
    ];

    home.file = lib.mkMerge [
      # 全セッションで読まれるユーザーレベルの指示。
      # 常時トークンを消費するので最小限に留め、詳しい手順は下のフックに持たせている。
      #
      # 「タスク管理」の節は 3 択で末尾に連結する:
      #   - dotfiles.devTracker.enable が true -> INSTRUCTIONS.dev-tracker.md (pjp-dev-tracker)
      #   - devTracker が false かつ dotfiles.ccPages.enable が true -> INSTRUCTIONS.cc-pages-tracker.md (pjp-cc-pages-tracker)
      #   - それ以外 -> 連結なし
      # skill を隠したマシンに節だけが残ると、Claude が無い skill を探しに行ったり、
      # skillOverrides を外そうとしたりするため。
      {
        ".claude/CLAUDE.md".source = agentRender.composeInstructions {
          host = renderHost;
          target = "claude";
          agentsDir = agentsRoot;
          head = "head/linux-claude.md";
          tracker = taskTracker;
        };
      }

      # Claude Code の skillOverrides へ流す値。
      {
        ".local/state/dotfiles/claude-skill-overrides.json".text =
          builtins.toJSON {
            "pjp-cc-pages-tracker" = if ccPagesTracker then "on" else "off";
            "pjp-dev-tracker" = if config.dotfiles.devTracker.enable then "on" else "off";
            "pjp-t3-hub" = "off";
          }
          + "\n";
      }

      # claude-<名前> のアカウント一覧。bootstrap-claude-accounts.sh がこれを読んで
      # ~/.claude-<名前>/ を用意する。agent-selector も既定のアカウントの並びとして読む。
      {
        ".local/state/dotfiles/claude-accounts.json".text = builtins.toJSON accounts + "\n";
      }

      # Claude のセッションに渡す env (settings.json の env)。git の設定 (GIT_CONFIG_*) と、
      # Bash tool の shell (CLAUDE_CODE_SHELL) と、plugin を https で取る印 (CLAUDE_CODE_PLUGIN_PREFER_HTTPS) と、
      # Claude の会話からの feedback の送信を止める印 (CLAUDE_CODE_SEND_FEEDBACK・DISABLE_FEEDBACK_COMMAND。どのホストでも) と、
      # Claude Code の自動更新を止める印 (DISABLE_AUTOUPDATER・DISABLE_INSTALLATION_CHECKS・FORCE_AUTOUPDATE_PLUGINS。どのホストでも)。
      {
        ".local/state/dotfiles/claude-env.json".text =
          builtins.toJSON {
            managed = lib.unique (map (p: p.k) (gitConfigBase ++ gitConfigGh));
            gitConfig = gitConfigBase ++ lib.optionals config.dotfiles.agents.gitViaGh.enable gitConfigGh;
            managedVars = [
              "CLAUDE_CODE_SHELL"
              "CLAUDE_CODE_PLUGIN_PREFER_HTTPS"
              "CLAUDE_CODE_SEND_FEEDBACK"
              "DISABLE_FEEDBACK_COMMAND"
              "DISABLE_AUTOUPDATER"
              "DISABLE_INSTALLATION_CHECKS"
              "FORCE_AUTOUPDATE_PLUGINS"
              "PJP_PR_ASSIGNEE"
            ];
            vars = {
              CLAUDE_CODE_SHELL = claudeShell;
              # Claude が下書きする feedback (SendFeedback) を止める。DISABLE_FEEDBACK_COMMAND だけでも止まるが、
              # /feedback を手で使いたくなって DISABLE_FEEDBACK_COMMAND を外しても、下書きは止めたままにする
              CLAUDE_CODE_SEND_FEEDBACK = "0";
              # /feedback と、同じ口で送る /bug・/share、Claude が下書きする feedback を止める
              DISABLE_FEEDBACK_COMMAND = "1";
              # Claude Code の版は dotfiles が決める (nix/pkgs/claude-code/releases.json。Windows も同じ版)。package manager の置き場所でない
              # claude は自分を native の install と読み、自動更新で ~/.local/share/claude と ~/.local/bin に新しい版を入れて固定した版から外れる
              # ので止める (Linux は nix/pkgs/claude-code の包みも同じ値を立てる)。native の置き場所の警告も出さず (claude install を勧めない)、
              # DISABLE_AUTOUPDATER が一緒に止める plugin の自動更新は続ける
              DISABLE_AUTOUPDATER = "1";
              DISABLE_INSTALLATION_CHECKS = "1";
              FORCE_AUTOUPDATE_PLUGINS = "1";
            }
            // lib.optionalAttrs config.dotfiles.agents.gitViaGh.enable {
              CLAUDE_CODE_PLUGIN_PREFER_HTTPS = "1";
            }
            // lib.optionalAttrs (config.dotfiles.agents.prAssignee != null) {
              PJP_PR_ASSIGNEE = config.dotfiles.agents.prAssignee;
            };
          }
          + "\n";
      }

      # footer のリンク (settings.json の footerLinksRegexes)。
      {
        ".local/state/dotfiles/claude-footer-links.json".text = fillCcPagesPort (
          claudeRoot + "/footer-links.json"
        );
      }

      # モデルごとの値 (settings.json の modelSettings に足す)。今は auto-compact の窓を 1M に固定する autoCompactWindow だけ。
      # Windows の runner (手順 claude-model-settings) も同じファイルを repo から読む。
      {
        ".local/state/dotfiles/claude-model-settings.json".source = claudeRoot + "/model-settings.json";
      }

      # claude の token の置き場の宣言 (tokens)。宣言が無くても {"accounts":{}} を書く (dotfiles-private の ADR 123)。
      {
        ".local/state/dotfiles/claude-tokens.json".text = claudeTokens.stateText cfg.tokens;
      }

      # 素の claude を token で起こす wrapper (default を宣言したホストだけ)。
      (lib.mkIf bareToken {
        "${bareBinRel}/claude".source = "${claudeAccount}/bin/claude-account";
      })

      # PreToolUse フック。Nix 管理パスを編集しようとしたときだけ介入する。
      #
      # フックの **登録** は ~/.claude/settings.json に書く必要があるが、
      # そのファイルは Claude Code 自身が書き換える (権限の「常に許可」など) ため
      # Nix 管理下に置けない。スクリプトだけを配置し、登録はマシンごとに手で行う。
      # 手順は scripts/bootstrap-claude-hook.sh と nix/README.md を参照。
      #
      # Bash の hook は 1 本ずつ登録せず、入口 bash-hooks.sh がまとめて流す (隣の hook を source するので、並べる hook も全部ここに置く)
      {
        ".claude/hooks/bash-hooks.sh" = {
          source = claudeRoot + "/hooks/bash-hooks.sh";
          executable = true;
        };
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
      # 打つ前に、会話の画面に「どこから・何を・承認の画面はどの接続の端末に出るか」を知らせ、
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

      # PreToolUse フック (matcher Bash)。public な repo への git push・gh pr create・gh release・gh api の書き込み・glab mr などの手前で、
      # 禁止語の一覧 (dotfiles-private の public-vocab/deny.txt) の突き合わせと、AI の検査の印 (skill pjp-public-vocab-check。
      # ~/.local/state/pjp-public-vocab/marks) を見て、確かめていないものを止める (public 語彙の関門。消しきれない語が public に
      # 残らないように)。同じ script は、引数を渡すと検査の CLI (check・mark) になる。option は
      # 持たない (マシンごとに変える値は一覧の置き場だけで、hook が env と clone の場所から探す)。登録は上と同じく
      # scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/public-vocab-guard.sh" = {
          source = claudeRoot + "/hooks/public-vocab-guard.sh";
          executable = true;
        };
      }

      # PreToolUse フック (matcher Bash)。venv・project の外 (system・user の環境) へ入れる install と、
      # terraform・tofu・terragrunt で実物 (資源か state) を変える操作を打つ前に止める。
      # 状態ファイル (~/.local/state/dotfiles/iac-guard.json) は home/modules/agents.nix が書き出す。
      {
        ".claude/hooks/install-iac-guard.sh" = {
          source = claudeRoot + "/hooks/install-iac-guard.sh";
          executable = true;
        };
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
      # gh の認証ユーザーを Assignees に付けて確かめるよう Claude に念を押す (ADR 039)。決まりの正本は public な agent-skills の
      # skill pjp-gh-pr-create (setup の bootstrap-agent-skills が配る) で、settings.json の skillOverrides でその skill を止めたマシンでは黙る (option は無い)。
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

      # PreToolUse・PostToolUse・PostToolUseFailure フック (matcher Bash)。Notion の CLI の ntn を素で打とうとしたとき (pjp notion-profile
      # ntn・exec で包んでいない) と、tool の出力に ntn の認証の失敗 (Failed to create keychain entry など) が出たときに、skill
      # pjp-notion-profile の節「ntn login を頼む前に」を読むよう 1 文で Claude に知らせる。止めない。同じ会話ではそれぞれ 1 回だけ。
      # skill が無いマシン (agent-skills-private を取れない) と、skillOverrides でその skill を止めたマシンでは黙る (option は無い)。
      # 登録は上と同じく scripts/bootstrap-claude-hook.sh。
      {
        ".claude/hooks/ntn-auth-nudge.sh" = {
          source = claudeRoot + "/hooks/ntn-auth-nudge.sh";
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

      # hc (herdr-core) の skill。herdr-core のパッケージは skill を同梱せず、`hc --skill` が手引きを出すので、build の中で
      # それに frontmatter を足した SKILL.md を作って張る (pkgs/herdr-core/claude-skill.nix。中身は home.packages の hc と同じ版で、
      # releases.json を上げれば作り直る)。名前は公式の CLI の名前どおり hc。herdr-core を入れないホスト (dotfiles.herdrCore.enable が
      # false。macOS・客先の PC など) には張らない。確かめるのは tests/claude-hc-skill.nix (flake の checks)
      (lib.mkIf config.dotfiles.herdrCore.enable {
        ".claude/skills/hc".source = hcSkill;
      })

      (agentRender.buildPublicSkills {
        host = renderHost;
        target = "claude";
        destPrefix = ".claude/skills";
        inherit skillsDir;
        names = publicSkillNames;
      })
      (linkEntries "agents")
      (linkEntries "commands")

      # ハブと子の土台の skill (上の gatedSkills・claudeBaseSkills)。agent-skills-private を使わないホストは、ここで配置する
      (lib.mkIf (!config.dotfiles.privateSkills.enable) (
        agentRender.buildPublicSkills {
          host = renderHost;
          target = "claude";
          destPrefix = ".claude/skills";
          inherit skillsDir;
          names = claudeBaseSkills;
        }
      ))
      # agent-skills-private を使うホストは、名前と store のパスを書くだけにする (配置は bootstrap-claude-skills.sh。表が空でも書き、外した
      # 名前の土台の skill を外させる)。確かめるのは tests/claude-hub-skills.nix (flake の checks)
      (lib.mkIf config.dotfiles.privateSkills.enable {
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
