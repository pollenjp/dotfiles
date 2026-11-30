# Antigravity (agy) の設定。
#
# dotfiles.agy.enable = true のホストに、~/.gemini/ 配下の宣言的な設定と agy-git ラッパーを配置する。
# dotfiles.claude.enable = false のホストでも単独で動くよう、guard スクリプトと statusLine スクリプトは
# ~/.gemini/antigravity-cli/ の下に直接配置する (~/.claude/ に依存しない)。
#
# 配置するもの:
#   - ~/.gemini/AGENTS.md
#       files/agents/head/linux-agy.md + files/agents/INSTRUCTIONS.md (agy 向け展開)
#       + (devTracker.enable なら files/agents/INSTRUCTIONS.dev-tracker.md)
#   - ~/.gemini/config/skills/<name>
#       files/claude/skills/* のうち無効 skill (pjp-t3-hub) と README.md を除いた公開 skill、
#       および herdr (herdr.enable) / hc (herdrCore.enable) の skill。
#       ハブと子の土台の skill (groups.skills) は claude.nix と同じく、privateSkills が on のときは
#       ~/.local/state/dotfiles/agy-base-skills.tsv 経由で bootstrap-agy-skills.sh が張る。
#   - ~/.gemini/antigravity-cli/hooks/{agy-pretool-adapter,docs-guard,xref-guard,gist-guard,
#       install-iac-guard,nix-managed-guard,op-reason-guard}.sh
#   - ~/.gemini/antigravity-cli/statusline-command.sh (@ccPagesPort@ を埋めたもの)
#   - ~/.local/state/dotfiles/agy-skills.json (無効 skill 一覧。bootstrap-agy-skills.sh が読む)
#   - PATH の agy-git (git の環境変数だけを agy へ渡して起動するラッパー)
#
# ~/.gemini/config/hooks.json・~/.gemini/antigravity-cli/settings.json・claude-skills からの
# skills / rules 配布は、agy やユーザーが実行時に書き換える領域のため、setup の
# bootstrap-agy-{skills,hooks,settings}.sh が管理する。
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles.agy;
  claudeCfg = config.dotfiles.claude;
  claudeRoot = ../../files/claude;
  agentsRoot = ../../files/agents;
  agyRoot = ../../files/agy;
  agentRender = import ../../lib/agent-render.nix { inherit lib; };

  groups = import ../../lib/groups.nix;
  gatedSkills = builtins.attrNames groups.skills;
  baseSkills = builtins.filter (groups.linuxSkillOn config.dotfiles) gatedSkills;

  # Antigravity は skillOverrides を持たないため、無効にすべき skill は配置自体を除外する。
  # pjp-t3-hub は常時 off、pjp-dev-tracker は devTracker が off のとき除外する。
  disabledSkills = [ "pjp-t3-hub" ] ++ lib.optional (!claudeCfg.devTracker.enable) "pjp-dev-tracker";

  agentsMd = agentRender.composeInstructions {
    target = "agy";
    headFile = agentsRoot + "/head/linux-agy.md";
    commonFile = agentsRoot + "/INSTRUCTIONS.md";
    devTrackerFile =
      if claudeCfg.devTracker.enable then agentsRoot + "/INSTRUCTIONS.dev-tracker.md" else null;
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
  publicSkillEntries = agentRender.buildPublicSkills {
    target = "agy";
    destPrefix = ".gemini/config/skills";
    inherit skillsDir;
    names = publicSkillNames;
  };

  agyBaseSkills = builtins.filter (
    name:
    !(builtins.elem name disabledSkills)
    && agentRender.supportsTarget "agy" (builtins.readFile (skillsDir + "/${name}/SKILL.md"))
  ) baseSkills;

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
  ++ lib.optionals claudeCfg.gitViaGh.enable (import ../../lib/git-via-gh.nix);

  gitConfigShellLines = lib.concatMapStrings (e: ''
    export "GIT_CONFIG_KEY_''${_idx}=${e.k}"
    export "GIT_CONFIG_VALUE_''${_idx}=${e.v}"
    _idx=$((_idx + 1))
  '') gitConfigEntries;

  agyGit = pkgs.writeShellScriptBin "agy-git" ''
    set -eu -o pipefail
    _idx=0
    if [[ ''${GIT_CONFIG_COUNT-} =~ ^[0-9]+$ ]]; then
      _idx=''${GIT_CONFIG_COUNT}
    fi
    ${gitConfigShellLines}
    export "GIT_CONFIG_COUNT=''${_idx}"
    unset _idx
    exec agy "$@"
  '';

  guardScripts = [
    "docs-guard.sh"
    "xref-guard.sh"
    "gist-guard.sh"
    "install-iac-guard.sh"
    "nix-managed-guard.sh"
    "op-reason-guard.sh"
  ];
in

lib.mkIf cfg.enable {
  assertions = [
    {
      # Antigravity のグローバル AGENTS.md は 24,000 bytes 上限で切り詰められる
      assertion = builtins.stringLength agentsMd <= 24000;
      message = ''
        agy.nix: 生成された ~/.gemini/AGENTS.md が 24,000 bytes を超えています (${toString (builtins.stringLength agentsMd)} bytes)。
        Antigravity は 24,000 bytes を超えた行を切り詰めるため、linux-agy.md または共通指示 (INSTRUCTIONS.md) を見直してください。
      '';
    }
  ];

  home.packages = [ agyGit ];

  home.file = lib.mkMerge [
    {
      ".gemini/AGENTS.md".text = agentsMd;

      # bootstrap-agy-skills.sh が無効 skill の除外と掃除に使う状態ファイル
      ".local/state/dotfiles/agy-skills.json".text =
        builtins.toJSON {
          version = 1;
          inherit disabledSkills;
        }
        + "\n";

      # PreToolUse アダプタと statusLine (claude.enable = false でも単独で動く)
      ".gemini/antigravity-cli/hooks/agy-pretool-adapter.sh" = {
        source = agyRoot + "/hooks/agy-pretool-adapter.sh";
        executable = true;
      };
      ".gemini/antigravity-cli/statusline-command.sh" = {
        text = fillCcPagesPort (claudeRoot + "/statusline-command.sh");
        executable = true;
      };
    }

    # 6 つの既存 guard スクリプトを ~/.gemini/antigravity-cli/hooks/ へ配置する
    (builtins.listToAttrs (
      map (
        name:
        lib.nameValuePair ".gemini/antigravity-cli/hooks/${name}" {
          source = claudeRoot + "/hooks/${name}";
          executable = true;
        }
      ) guardScripts
    ))

    # claude.enable = false のホストでも install-iac-guard.sh が iacGuard.enable を読めるようにする
    (lib.mkIf (!claudeCfg.enable) {
      ".local/state/dotfiles/claude-iac-guard.json".text =
        builtins.toJSON {
          enable = claudeCfg.iacGuard.enable;
        }
        + "\n";
    })

    (lib.mkIf config.dotfiles.herdr.enable {
      ".gemini/config/skills/herdr".source = "${pkgs.herdr}/share/skills/herdr/herdr";
    })

    (lib.mkIf config.dotfiles.herdrCore.enable {
      ".gemini/config/skills/hc".source = hcSkill;
    })

    publicSkillEntries

    # ハブと子の土台の skill (groups.skills)。claude.nix と同じく、privateSkills が on のときは TSV に書き出して
    # bootstrap-agy-skills.sh に任せる
    (lib.mkIf (!claudeCfg.privateSkills.enable) (
      agentRender.buildPublicSkills {
        target = "agy";
        destPrefix = ".gemini/config/skills";
        inherit skillsDir;
        names = agyBaseSkills;
      }
    ))
    (lib.mkIf claudeCfg.privateSkills.enable {
      ".local/state/dotfiles/agy-base-skills.tsv".text = lib.concatMapStrings (
        name: "${name}\t${skillsDir + "/${name}"}\n"
      ) agyBaseSkills;
    })
  ];
}
