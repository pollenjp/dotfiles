# Antigravity (agy) の設定。
#
# dotfiles.agy.enable = true のホストに、~/.gemini/ 配下の宣言的な設定と agy-git ラッパーを配置する。
# dotfiles.claude.enable = false のホストでも単独で動くよう、guard スクリプトと statusLine スクリプトは
# ~/.gemini/antigravity-cli/ の下に直接配置する (~/.claude/ に依存しない)。
#
# 配置するもの:
#   - ~/.gemini/AGENTS.md
#       files/agents/head/linux-agy.md + files/agents/INSTRUCTIONS.md (agy 向け展開)
#       + (devTracker.enable なら files/agents/INSTRUCTIONS.dev-tracker.md、
#          それ以外で ccPages.enable なら files/agents/INSTRUCTIONS.cc-pages-tracker.md)
#   - ~/.gemini/config/skills/<name>
#       files/claude/skills/* のうち無効 skill (pjp-t3-hub) と README.md を除いた公開 skill、
#       および hc (herdrCore.enable) の skill。public な agent-skills の skill は setup の bootstrap-agent-skills.sh が配る。
#       ハブと子の土台の skill (groups.skills) は claude.nix と同じく、privateSkills が on のときは
#       ~/.local/state/dotfiles/agy-base-skills.tsv 経由で bootstrap-agy-skills.sh が張る。
#   - ~/.gemini/antigravity-cli/hooks/{bash-hooks,agy-hooks,docs-guard,xref-guard,gist-guard,
#       install-iac-guard,nix-managed-guard,op-reason-guard,public-vocab-guard}.sh
#   - ~/.gemini/config/skills/<superpowers の skill>/
#       superpowers (obra/superpowers) の skill (pkgs/superpowers。版は pkgs/superpowers/release.json)。無効 skill に挙げたものは除く
#   - ~/.gemini/antigravity-cli/hooks/{pr-assignee-nudge,video-offer-nudge,lang-nudge,run-through-nudge,ntn-auth-nudge}.sh
#       (念押しの hook。guard と同じく Claude Code のものを、入口 bash-hooks.sh と agy-hooks.sh が入力と答えの形を直して流す)
#   - ~/.gemini/antigravity-cli/hooks/{agy-pretool-adapter,agy-nudge-adapter}.sh (1 本ずつ登録した前の版の登録が呼ぶ口)
#   - ~/.gemini/antigravity-cli/statusline-command.sh (@ccPagesPort@ を埋めたもの)
#   - ~/.local/state/dotfiles/agy-skills.json (無効 skill 一覧。bootstrap-agy-skills.sh が読む)
#   - PATH の agy-git (git の環境変数だけを agy へ渡して起動するラッパー)
#
# ~/.gemini/config/hooks.json・~/.gemini/antigravity-cli/{keybindings,settings}.json・claude-skills からの
# skills / rules 配布は、agy やユーザーが実行時に書き換える領域のため、setup の
# bootstrap-agy-{skills,hooks,keybindings,settings}.sh が管理する。
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles.agy;
  claudeRoot = ../../files/claude;
  agentsRoot = ../../files/agents;
  agyRoot = ../../files/agy;
  agentRender = import ../../lib/agent-render.nix { inherit lib pkgs; };
  # skill と共通指示の <!-- @host: … --> を出し分けるホストの値 (pjp-render の --host。lib/agent-render.nix)
  renderHost = agentRender.hostOf config.dotfiles;

  groups = import ../../lib/groups.nix;
  gatedSkills = builtins.attrNames groups.skills;
  baseSkills = builtins.filter (groups.linuxSkillOn config.dotfiles) gatedSkills;

  # Antigravity は skillOverrides を持たないため、無効にすべき skill は配置自体を除外する。
  # pjp-t3-hub は常時 off、pjp-dev-tracker は devTracker が off のとき除外し、
  # pjp-cc-pages-tracker は devTracker が off かつ ccPages が on のときだけ有効にする。
  ccPagesTracker = !config.dotfiles.devTracker.enable && config.dotfiles.ccPages.enable;
  taskTracker =
    if config.dotfiles.devTracker.enable then
      "INSTRUCTIONS.dev-tracker.md"
    else if ccPagesTracker then
      "INSTRUCTIONS.cc-pages-tracker.md"
    else
      null;

  disabledSkills = [
    "pjp-t3-hub"
  ]
  ++ lib.optional (!config.dotfiles.devTracker.enable) "pjp-dev-tracker"
  ++ lib.optional (!ccPagesTracker) "pjp-cc-pages-tracker";

  # Antigravity のグローバル AGENTS.md は 24,000 bytes 上限で切り詰められるので、超えたら build で止める
  agentsMd = agentRender.composeInstructions {
    host = renderHost;
    target = "agy";
    agentsDir = agentsRoot;
    head = "head/linux-agy.md";
    tracker = taskTracker;
    maxBytes = 24000;
    maxBytesMessage = "agy.nix: 生成された ~/.gemini/AGENTS.md が 24,000 bytes を超えています。Antigravity は 24,000 bytes を超えた行を切り詰めるため、linux-agy.md または共通指示 (INSTRUCTIONS.md) を見直してください";
  };

  ccPagesPort = if config.dotfiles.ccPages.port == null then 7777 else config.dotfiles.ccPages.port;
  fillCcPagesPort =
    file:
    builtins.replaceStrings [ "@ccPagesPort@" ] [ (toString ccPagesPort) ] (builtins.readFile file);

  # 公開 skill (README.md・無効 skill・gatedSkills・pjp-targets 対象外を除く) を agy 向けに展開して実体配置する
  skillsDir = claudeRoot + "/skills";
  publicSkillNames = builtins.attrNames (
    lib.filterAttrs (
      name: ty:
      ty == "directory"
      && name != "README.md"
      && !(builtins.elem name disabledSkills)
      && !(builtins.elem name gatedSkills)
    ) (builtins.readDir skillsDir)
  );
  # 話題ごとの skill (metadata の pjp-pack) は、privateSkills が on のとき、土台の skill と同じく bootstrap-agy-skills.sh に任せる。agy の一覧から
  # 外すかは pack の入口を配るかで決まり、入口の多くは評価では見えない agent-skills-private にあるため。
  # off のときは、ハブの入口 (pjp-pack-hc) を配るホストでも、ここで張る hc の pack の skill を一覧に残す (2 本だけで上限に遠く、評価の中でも
  # 印を足す形を持つほどではない。Windows の agy-files と、agent-skills を配る bootstrap-agent-skills.sh は、このホストでも外す)
  skillMd = name: builtins.readFile (skillsDir + "/${name}/SKILL.md");
  inPack = name: lib.hasInfix "\n  pjp-pack: " (skillMd name);
  publicSkillEntries = agentRender.buildPublicSkills {
    host = renderHost;
    target = "agy";
    destPrefix = ".gemini/config/skills";
    inherit skillsDir;
    names = builtins.filter (
      name: !config.dotfiles.privateSkills.enable || !(inPack name)
    ) publicSkillNames;
  };

  forAgy = builtins.filter (
    name: !(builtins.elem name disabledSkills) && agentRender.supportsTarget "agy" (skillMd name)
  );
  agyBaseSkills = forAgy baseSkills;

  hcSkill = pkgs.callPackage ../../pkgs/herdr-core/claude-skill.nix {
    herdr-core = pkgs.callPackage ../../pkgs/herdr-core { };
  };

  # agy の実行時にだけ渡す git の設定 (対話シェルの素の git には影響させない)。
  # 既に GIT_CONFIG_* が環境にある場合は後ろへ連番で足す。
  gitConfigEntries = [
    {
      k = "commit.gpgsign";
      v = "false";
    }
    {
      k = "tag.gpgsign";
      v = "false";
    }
  ]
  ++ lib.optionals config.dotfiles.agents.gitViaGh.enable (import ../../lib/git-via-gh.nix);

  gitConfigShellLines = lib.concatMapStrings (e: ''
    export "GIT_CONFIG_KEY_''${_idx}=${e.k}"
    export "GIT_CONFIG_VALUE_''${_idx}=${e.v}"
    _idx=$((_idx + 1))
  '') gitConfigEntries;

  prAssignee = config.dotfiles.agents.prAssignee;

  agyGit = pkgs.writeShellScriptBin "agy-git" ''
    set -eu -o pipefail
    _idx=0
    if [[ ''${GIT_CONFIG_COUNT-} =~ ^[0-9]+$ ]]; then
      _idx=''${GIT_CONFIG_COUNT}
    fi
    ${gitConfigShellLines}
    export "GIT_CONFIG_COUNT=''${_idx}"
    unset _idx
    ${lib.optionalString (prAssignee != null) "export PJP_PR_ASSIGNEE=${lib.escapeShellArg prAssignee}"}
    exec agy "$@"
  '';

  guardScripts = [
    "bash-hooks.sh" # 入口 (下の hook を並べて流す)
    "docs-guard.sh"
    "xref-guard.sh"
    "gist-guard.sh"
    "install-iac-guard.sh"
    "nix-managed-guard.sh"
    "op-reason-guard.sh"
    "public-vocab-guard.sh"
  ];

  # 念押しの hook (nudge)。Claude Code の hook をそのまま置き、入口が入力を直して流す
  nudgeScripts = [
    "pr-assignee-nudge.sh"
    "video-offer-nudge.sh"
    "lang-nudge.sh"
    "run-through-nudge.sh"
    "ntn-auth-nudge.sh"
  ];

  # superpowers の skill (Claude Code は公式の plugin が入れる。agy・Codex には plugin を入れず、skill の置き場に張る)
  superpowers = pkgs.callPackage ../../pkgs/superpowers { };
  superpowersSkillEntries = builtins.listToAttrs (
    map (
      name:
      lib.nameValuePair ".gemini/config/skills/${name}" { source = "${superpowers}/skills/${name}"; }
    ) (builtins.filter (name: !(builtins.elem name disabledSkills)) superpowers.skills)
  );
in

lib.mkIf cfg.enable {
  home.packages = [ agyGit ];

  home.file = lib.mkMerge [
    {
      ".gemini/AGENTS.md".source = agentsMd;

      # bootstrap-agy-skills.sh が無効 skill の除外と掃除に使う状態ファイル
      ".local/state/dotfiles/agy-skills.json".text =
        builtins.toJSON {
          version = 1;
          inherit disabledSkills;
        }
        + "\n";

      # 入口 bash-hooks.sh が読む、Antigravity の入力と答えの直し方 と statusLine (claude.enable = false でも単独で動く)
      ".gemini/antigravity-cli/hooks/agy-hooks.sh" = {
        source = agyRoot + "/hooks/agy-hooks.sh";
        executable = true;
      };
      # 1 本ずつ登録した前の版の登録が呼ぶ口 (setup が登録を書き直すまでの間も hook が効くように残す)
      ".gemini/antigravity-cli/hooks/agy-pretool-adapter.sh" = {
        source = agyRoot + "/hooks/agy-pretool-adapter.sh";
        executable = true;
      };
      ".gemini/antigravity-cli/hooks/agy-nudge-adapter.sh" = {
        source = agyRoot + "/hooks/agy-nudge-adapter.sh";
        executable = true;
      };
      ".gemini/antigravity-cli/statusline-command.sh" = {
        text = fillCcPagesPort (claudeRoot + "/statusline-command.sh");
        executable = true;
      };
    }

    # 入口と、7 つの guard と念押しの hook を ~/.gemini/antigravity-cli/hooks/ へ配置する
    (builtins.listToAttrs (
      map (
        name:
        lib.nameValuePair ".gemini/antigravity-cli/hooks/${name}" {
          source = claudeRoot + "/hooks/${name}";
          executable = true;
        }
      ) (guardScripts ++ nudgeScripts)
    ))

    (lib.mkIf config.dotfiles.herdrCore.enable {
      ".gemini/config/skills/hc".source = hcSkill;
    })

    publicSkillEntries

    superpowersSkillEntries

    # ハブと子の土台の skill (groups.skills)。claude.nix と同じく、privateSkills が on のときは (話題ごとの skill も) TSV に書き出して
    # bootstrap-agy-skills.sh に任せる
    (lib.mkIf (!config.dotfiles.privateSkills.enable) (
      agentRender.buildPublicSkills {
        host = renderHost;
        target = "agy";
        destPrefix = ".gemini/config/skills";
        inherit skillsDir;
        names = agyBaseSkills;
      }
    ))
    (lib.mkIf config.dotfiles.privateSkills.enable {
      ".local/state/dotfiles/agy-base-skills.tsv".text = lib.concatMapStrings (
        name: "${name}\t${skillsDir + "/${name}"}\n"
      ) (agyBaseSkills ++ forAgy (builtins.filter inPack publicSkillNames));
    })
  ];
}
