# Codex CLI の設定。
#
# dotfiles.codex.enable = true のホストに、~/.codex/ 配下の宣言的な設定と codex-git ラッパーを配置する。
# dotfiles.claude.enable = false かつ dotfiles.agy.enable = false のホストでも単独で動くよう、
# guard スクリプトは ~/.codex/hooks/ の下に直接配置する (~/.claude/ に依存しない)。
#
# 配置するもの:
#   - ~/.codex/AGENTS.md
#       files/agents/head/linux-codex.md + files/agents/INSTRUCTIONS.md
#       + (devTracker.enable なら files/agents/INSTRUCTIONS.dev-tracker.md、
#          それ以外で ccPages.enable なら files/agents/INSTRUCTIONS.cc-pages-tracker.md) を codex 向けに展開したもの
#       (32,768 bytes 上限を build 時に検査)
#   - ~/.codex/skills/<name>/
#       files/claude/skills/* のうち無効 skill・gatedSkills・pjp-targets 対象外を除いた公開 skill を
#       codex 向けに展開して実体配置 (SKILL.md・references/**・pjp-env.txt)、
#       および hc (herdrCore.enable) の skill。public な agent-skills の skill は setup の bootstrap-agent-skills.sh が配る。
#       ハブと子の土台の skill (groups.skills) は privateSkills が on のときは
#       ~/.local/state/dotfiles/codex-base-skills.tsv 経由で bootstrap-codex-skills.sh が配置する。
#   - ~/.codex/hooks/{bash-hooks,codex-hooks,docs-guard,xref-guard,gist-guard,
#       install-iac-guard,nix-managed-guard,op-reason-guard,public-vocab-guard}.sh
#   - ~/.codex/skills/<superpowers の skill>/
#       superpowers (obra/superpowers) の skill (pkgs/superpowers。版は pkgs/superpowers/release.json)。無効 skill に挙げたものは除く
#   - ~/.codex/hooks/{pr-assignee-nudge,video-offer-nudge,lang-nudge,run-through-nudge,ntn-auth-nudge}.sh
#       (念押しの hook。guard と同じく Claude Code のものを、入口 bash-hooks.sh と codex-hooks.sh が入力と答えの形を直して流す)
#   - ~/.codex/hooks/{codex-pretool-adapter,codex-nudge-adapter}.sh (1 本ずつ登録した前の版の登録が呼ぶ口)
#   - ~/.local/state/dotfiles/codex-skills.json (無効 skill 一覧。bootstrap-codex-skills.sh が読む)
#   - PATH の codex-git (git の環境変数だけを codex へ渡して起動するラッパー)
#
# ~/.codex/config.toml・~/.codex/hooks.json・agent-skills-private (旧 claude-skills) からの
# skills 配布は、codex やユーザーが実行時に書き換える領域のため、setup の
# bootstrap-codex-{config,hooks,skills}.sh が管理する。
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles.codex;
  claudeRoot = ../../files/claude;
  agentsRoot = ../../files/agents;
  codexRoot = ../../files/codex;
  agentRender = import ../../lib/agent-render.nix { inherit lib pkgs; };
  # skill と共通指示の <!-- @host: … --> を出し分けるホストの値 (pjp-render の --host。lib/agent-render.nix)
  renderHost = agentRender.hostOf config.dotfiles;

  groups = import ../../lib/groups.nix;
  gatedSkills = builtins.attrNames groups.skills;
  baseSkills = builtins.filter (groups.linuxSkillOn config.dotfiles) gatedSkills;

  # Codex は skillOverrides を持たないため、無効にすべき skill は配置自体を除外する。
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

  # Codex CLI のグローバル AGENTS.md は 32,768 bytes 上限 (project_doc_max_bytes 既定) なので、超えたら build で止める
  agentsMd = agentRender.composeInstructions {
    host = renderHost;
    target = "codex";
    agentsDir = agentsRoot;
    head = "head/linux-codex.md";
    tracker = taskTracker;
    maxBytes = 32768;
    maxBytesMessage = "codex.nix: 生成された ~/.codex/AGENTS.md が 32,768 bytes を超えています。Codex CLI の既定上限 (32,768 bytes) を超えると切り詰められるため、head/linux-codex.md または共通節を見直してください";
  };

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
    host = renderHost;
    target = "codex";
    destPrefix = ".codex/skills";
    inherit skillsDir;
    names = publicSkillNames;
  };

  codexBaseSkills = builtins.filter (
    name:
    !(builtins.elem name disabledSkills)
    && agentRender.supportsTarget "codex" (builtins.readFile (skillsDir + "/${name}/SKILL.md"))
  ) baseSkills;

  hcSkill = pkgs.callPackage ../../pkgs/herdr-core/claude-skill.nix {
    herdr-core = pkgs.callPackage ../../pkgs/herdr-core { };
  };

  # codex の実行時にだけ渡す git の設定 (対話シェルの素の git には影響させない)。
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

  codexGit = pkgs.writeShellScriptBin "codex-git" ''
    set -eu -o pipefail
    _idx=0
    if [[ ''${GIT_CONFIG_COUNT-} =~ ^[0-9]+$ ]]; then
      _idx=''${GIT_CONFIG_COUNT}
    fi
    ${gitConfigShellLines}
    export "GIT_CONFIG_COUNT=''${_idx}"
    unset _idx
    ${lib.optionalString (prAssignee != null) "export PJP_PR_ASSIGNEE=${lib.escapeShellArg prAssignee}"}
    exec codex "$@"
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
      name: lib.nameValuePair ".codex/skills/${name}" { source = "${superpowers}/skills/${name}"; }
    ) (builtins.filter (name: !(builtins.elem name disabledSkills)) superpowers.skills)
  );
in

lib.mkIf cfg.enable {
  home.packages = [ codexGit ];

  home.file = lib.mkMerge [
    {
      ".codex/AGENTS.md".source = agentsMd;

      # bootstrap-codex-skills.sh が無効 skill の除外と掃除に使う状態ファイル
      ".local/state/dotfiles/codex-skills.json".text =
        builtins.toJSON {
          version = 1;
          inherit disabledSkills;
        }
        + "\n";

      # 入口 bash-hooks.sh が読む、Codex CLI の入力と答えの直し方 (claude.enable = false でも単独で動く)
      ".codex/hooks/codex-hooks.sh" = {
        source = codexRoot + "/hooks/codex-hooks.sh";
        executable = true;
      };
      # 1 本ずつ登録した前の版の登録が呼ぶ口 (setup が登録を書き直すまでの間も hook が効くように残す)
      ".codex/hooks/codex-pretool-adapter.sh" = {
        source = codexRoot + "/hooks/codex-pretool-adapter.sh";
        executable = true;
      };
      ".codex/hooks/codex-nudge-adapter.sh" = {
        source = codexRoot + "/hooks/codex-nudge-adapter.sh";
        executable = true;
      };
    }

    # 入口と、7 つの guard と念押しの hook を ~/.codex/hooks/ へ配置する
    (builtins.listToAttrs (
      map (
        name:
        lib.nameValuePair ".codex/hooks/${name}" {
          source = claudeRoot + "/hooks/${name}";
          executable = true;
        }
      ) (guardScripts ++ nudgeScripts)
    ))

    (lib.mkIf config.dotfiles.herdrCore.enable {
      ".codex/skills/hc".source = hcSkill;
    })

    publicSkillEntries

    superpowersSkillEntries

    # ハブと子の土台の skill (groups.skills)。privateSkills が on のときは TSV に書き出して bootstrap-codex-skills.sh に任せる
    (lib.mkIf (!config.dotfiles.privateSkills.enable) (
      agentRender.buildPublicSkills {
        host = renderHost;
        target = "codex";
        destPrefix = ".codex/skills";
        inherit skillsDir;
        names = codexBaseSkills;
      }
    ))
    (lib.mkIf config.dotfiles.privateSkills.enable {
      ".local/state/dotfiles/codex-base-skills.tsv".text = lib.concatMapStrings (
        name: "${name}\t${skillsDir + "/${name}"}\n"
      ) codexBaseSkills;
    })
  ];
}
