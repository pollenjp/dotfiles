# modules/codex.nix (dotfiles.codex.enable) が配置する ~/.codex/ のファイル・codex-git・agent-selector・shell 略語 x / codex-selector を確かめる。
# flake.nix の checks (codex-state) から呼ぶ。
#
# ## 確かめること
#
#   評価時 (assert。CI の `nix flake check --all-systems --no-build` でも落ちる)。render した中身 (AGENTS.md・SKILL.md。pjp-render が
#   build のときに作る) は、評価ではなくこの check の build で確かめる (下の built)
#     - minimum グループ (既定で dotfiles.codex.enable = false) には ~/.codex/ のファイル・codex-skills.json・
#       codex-git・agent-selector パッケージ・fish/bash の略語/alias x・codex-selector が一切入らない
#     - dotfiles.codex.enable = true かつ claude/agy が false の単独構成で評価でき、
#       ~/.codex/AGENTS.md (32,768 bytes 以下・YAML frontmatter なし・共通節あり・条件ブロック展開済み)・
#       ~/.codex/hooks/{bash-hooks.sh (入口),codex-hooks.sh,docs-guard.sh 等 7 本の guard と念押しの hook}・
#       ~/.local/state/dotfiles/{codex-skills.json,claude-iac-guard.json}・codex-git・agent-selector・略語/alias x・codex-selector が入る
#     - 入口の表 (codex-hooks.sh) に並ぶ hook が、全部入口の隣に置かれる (置き忘れると、その hook が流れない)
#     - codex の package は 1 つだけで、pkgs/codex (公式の release の build 済みの binary。版は pkgs/codex/releases.json) の
#       ものになり (nixpkgs の codex ではない)、minimum には入らない
#     - 略語/alias x と codex-selector は "agent-selector codex" になる
#     - タスク管理節と disabledSkills の 3 択:
#         - devTracker = false, ccPages = false -> タスク管理節なし、disabledSkills に pjp-t3-hub・pjp-dev-tracker・pjp-cc-pages-tracker
#         - devTracker = false, ccPages = true -> cc-pages-tracker 節あり、disabledSkills に pjp-t3-hub・pjp-dev-tracker
#         - devTracker = true -> dev-tracker 節あり、disabledSkills に pjp-t3-hub・pjp-cc-pages-tracker
#     - 公開 skill (pjp-secrets) は SKILL.md 実体配置され、hc が入り privateSkills が off なら土台 skill (pjp-hc-hub) も
#       @SKILL_DIR@ を展開して配置される (Linux だけ)。pjp-pack-hc (Codex に配らない入口)・無効 skill (pjp-t3-hub) は入らない
#     - frontmatter に disable-model-invocation: true がある公開 skill (pjp-dotfiles-apply-all) にだけ agents/openai.yaml が張られ、
#       中身 (build) は暗黙に呼ばない policy (policy.allow_implicit_invocation: false)
#     - superpowers の skill (pkgs/superpowers/release.json の skills) が ~/.codex/skills/<名前> に、pkgs/superpowers の skills/<名前> として張られる
#     - herdrCore.enable に応じて ~/.codex/skills/hc が張られる (旧 herdr の skill ~/.codex/skills/herdr はどの組でも張らない)
#     - privateSkills.enable = true のときは土台 skill を配置せず codex-base-skills.tsv に書く (pjp-pack-hc は除外)
#     - claude・agy・codex の 3 つを同時に有効にしても claude-iac-guard.json 等が衝突せず評価できる
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  groups = import ../lib/groups.nix;
  isLinux = pkgs.stdenv.hostPlatform.isLinux;
  gatedSkills = builtins.attrNames groups.skills;

  mkCodex =
    extra:
    (mkHome (
      {
        username = "tester";
        inherit system;
        group = "minimum";
      }
      // extra
    )).config;

  minimum = mkCodex { };
  codexOnly = mkCodex {
    modules = [
      {
        dotfiles.codex.enable = true;
        dotfiles.claude.enable = false;
        dotfiles.agy.enable = false;
      }
    ];
  };
  # hc が入り privateSkills が off: 土台 skill (pjp-hc-hub。@SKILL_DIR@ を書いた skill) を home-manager が配置する
  codexHub = mkCodex {
    modules = [
      {
        dotfiles.codex.enable = true;
        dotfiles.claude.enable = false;
        dotfiles.agy.enable = false;
        dotfiles.herdrCore.enable = isLinux;
      }
    ];
  };
  codexDevTracker = mkCodex {
    modules = [
      {
        dotfiles.codex.enable = true;
        dotfiles.claude.enable = false;
        dotfiles.agy.enable = false;
        dotfiles.privateSkills.enable = true;
        dotfiles.devTracker.enable = true;
        dotfiles.ccPages.enable = true;
        dotfiles.herdrCore.enable = isLinux;
      }
    ];
  };
  codexCcPagesTracker = mkCodex {
    modules = [
      {
        dotfiles.codex.enable = true;
        dotfiles.claude.enable = false;
        dotfiles.agy.enable = false;
        dotfiles.ccPages.enable = true;
      }
    ];
  };
  allThree = mkCodex {
    modules = [
      {
        dotfiles.claude.enable = true;
        dotfiles.agy.enable = true;
        dotfiles.codex.enable = true;
        dotfiles.privateSkills.enable = true;
        dotfiles.herdrCore.enable = isLinux;
      }
    ];
  };

  files = cfg: cfg.home.file;
  hasFile = cfg: path: (files cfg) ? ${path};
  hasPkg = cfg: name: builtins.any (p: lib.getName p == name) cfg.home.packages;
  # home.packages の codex。pkgs/codex は公式の build 済みの binary (sourceProvenance が binaryNativeCode) で、nixpkgs の codex は
  # ソースから作る
  codexPkgs = cfg: builtins.filter (p: lib.getName p == "codex") cfg.home.packages;
  codexReleases = lib.importJSON ../pkgs/codex/releases.json;
  isReleaseCodex =
    p:
    lib.getVersion p == codexReleases.version
    && builtins.elem lib.sourceTypes.binaryNativeCode (p.meta.sourceProvenance or [ ]);
  # render した AGENTS.md (build の結果。中身は built で確かめる)
  agentsMd = cfg: (files cfg).".codex/AGENTS.md".source;
  skillsJson = cfg: builtins.fromJSON (files cfg).".local/state/dotfiles/codex-skills.json".text;
  wantX = "agent-selector codex";

  guardFiles = [
    ".codex/hooks/bash-hooks.sh"
    ".codex/hooks/codex-hooks.sh"
    ".codex/hooks/codex-pretool-adapter.sh"
    ".codex/hooks/docs-guard.sh"
    ".codex/hooks/xref-guard.sh"
    ".codex/hooks/gist-guard.sh"
    ".codex/hooks/install-iac-guard.sh"
    ".codex/hooks/nix-managed-guard.sh"
    ".codex/hooks/op-reason-guard.sh"
    ".codex/hooks/public-vocab-guard.sh"
    # 念押しの hook (nudge) とアダプタ
    ".codex/hooks/codex-nudge-adapter.sh"
    ".codex/hooks/pr-assignee-nudge.sh"
    ".codex/hooks/video-offer-nudge.sh"
    ".codex/hooks/lang-nudge.sh"
    ".codex/hooks/run-through-nudge.sh"
    ".codex/hooks/ntn-auth-nudge.sh"
  ];

  # 入口が流す hook (codex-hooks.sh の表 dotfiles_hook_names=(…) に並ぶ名前)
  entryHooks = lib.unique (
    lib.concatMap
      (
        m:
        lib.filter (w: lib.hasSuffix "-guard" w || lib.hasSuffix "-nudge" w) (
          lib.splitString " " (lib.head m)
        )
      )
      (
        lib.filter lib.isList (
          builtins.split "dotfiles_hook_names[+]?=\\(([^)]*)\\)" (
            builtins.readFile ../files/codex/hooks/codex-hooks.sh
          )
        )
      )
  );

  cases = [
    {
      name = "minimum には ~/.codex/ のファイル・codex-skills.json・codex-git・agent-selector・略語 x / codex-selector が入らない";
      ok =
        builtins.filter (lib.hasPrefix ".codex/") (builtins.attrNames (files minimum)) == [ ]
        && !(hasFile minimum ".local/state/dotfiles/codex-skills.json")
        && !(hasPkg minimum "codex-git")
        && !(hasPkg minimum "agent-selector")
        && !(minimum.programs.fish.shellAbbrs ? x)
        && !(minimum.programs.fish.shellAbbrs ? codex-selector)
        && !(minimum.programs.bash.shellAliases ? x)
        && !(minimum.programs.bash.shellAliases ? codex-selector);
    }
    {
      name = "入口の表 (codex-hooks.sh) に並ぶ hook (${toString (lib.length entryHooks)} 個) が、全部入口の隣に置かれる";
      ok =
        lib.length entryHooks >= 10
        && builtins.all (h: hasFile codexOnly ".codex/hooks/${h}.sh") entryHooks;
    }
    {
      name = "codex 単独 (claude/agy false) で AGENTS.md・hooks・iac-guard.json・notion.json・codex-git・agent-selector が配置される";
      ok =
        hasFile codexOnly ".codex/AGENTS.md"
        && builtins.all (hasFile codexOnly) guardFiles
        && hasFile codexOnly ".local/state/dotfiles/iac-guard.json"
        && hasFile codexOnly ".local/state/dotfiles/notion.json"
        && hasFile codexOnly ".local/state/dotfiles/heavy-jobs.json"
        && hasPkg codexOnly "codex-git"
        && hasPkg codexOnly "agent-selector";
    }
    {
      name = "codex の package は pkgs/codex (公式の release の build 済みの binary。版は releases.json) の 1 つだけで、minimum には入らない";
      ok =
        codexPkgs minimum == [ ]
        && builtins.length (codexPkgs codexOnly) == 1
        && builtins.all isReleaseCodex (codexPkgs codexOnly);
    }
    {
      name = "fish の abbr と bash の alias の x・codex-selector は agent-selector codex になる";
      ok =
        codexOnly.programs.fish.shellAbbrs.x == wantX
        && codexOnly.programs.fish.shellAbbrs.codex-selector == wantX
        && codexOnly.programs.bash.shellAliases.x == wantX
        && codexOnly.programs.bash.shellAliases.codex-selector == wantX;
    }
    {
      name = "devTracker = false かつ ccPages = false では disabledSkills に pjp-t3-hub・pjp-dev-tracker・pjp-cc-pages-tracker が入る";
      ok =
        (skillsJson codexOnly).disabledSkills == [
          "pjp-t3-hub"
          "pjp-dev-tracker"
          "pjp-cc-pages-tracker"
        ];
    }
    {
      name = "devTracker = false かつ ccPages = true では disabledSkills が pjp-t3-hub・pjp-dev-tracker になる";
      ok =
        (skillsJson codexCcPagesTracker).disabledSkills == [
          "pjp-t3-hub"
          "pjp-dev-tracker"
        ];
    }
    {
      name = "devTracker.enable = true では disabledSkills が pjp-t3-hub・pjp-cc-pages-tracker になる";
      ok =
        (skillsJson codexDevTracker).disabledSkills == [
          "pjp-t3-hub"
          "pjp-cc-pages-tracker"
        ];
    }
    {
      name = "公開 skill は実体配置され (@SKILL_DIR@ 展開済み)、pjp-pack-hc と pjp-t3-hub は入らない";
      ok =
        hasFile codexOnly ".codex/skills/pjp-secrets/SKILL.md"
        && (!isLinux || hasFile codexHub ".codex/skills/pjp-hc-hub/SKILL.md")
        && !(hasFile codexOnly ".codex/skills/pjp-pack-hc/SKILL.md")
        && !(hasFile codexOnly ".codex/skills/pjp-t3-hub/SKILL.md")
        && !(hasFile codexOnly ".codex/skills/README.md");
    }
    {
      name = "disable-model-invocation: true の公開 skill (pjp-dotfiles-apply-all) にだけ agents/openai.yaml を張る";
      ok =
        hasFile codexOnly ".codex/skills/pjp-dotfiles-apply-all/agents/openai.yaml"
        && !(hasFile codexOnly ".codex/skills/pjp-secrets/agents/openai.yaml");
    }
    {
      name = "superpowers の skill (release.json の skills) が ~/.codex/skills/<名前> に pkgs/superpowers の skills/<名前> として張られる";
      ok =
        let
          pin = lib.importJSON ../pkgs/superpowers/release.json;
        in
        builtins.all (
          n:
          hasFile codexOnly ".codex/skills/${n}"
          && lib.hasSuffix "-superpowers-skills-${pin.version}/skills/${n}" (
            toString (files codexOnly).".codex/skills/${n}".source
          )
        ) pin.skills
        && builtins.elem "brainstorming" pin.skills;
    }
    {
      name = "herdrCore.enable に応じて hc の skill が張られ、旧 herdr の skill はどの組でも張らない";
      ok =
        !(hasFile codexOnly ".codex/skills/herdr")
        && !(hasFile codexOnly ".codex/skills/hc")
        && !(hasFile codexDevTracker ".codex/skills/herdr")
        && (!isLinux || hasFile codexDevTracker ".codex/skills/hc");
    }
    {
      name = "privateSkills.enable = true のときは土台 skill を配置せず codex-base-skills.tsv に書く (pjp-pack-hc は除外)";
      ok =
        !(builtins.any (n: hasFile codexDevTracker ".codex/skills/${n}/SKILL.md") gatedSkills)
        && hasFile codexDevTracker ".local/state/dotfiles/codex-base-skills.tsv"
        && !(lib.hasInfix "pjp-pack-hc"
          (files codexDevTracker).".local/state/dotfiles/codex-base-skills.tsv".text
        )
        && (!isLinux || (files codexDevTracker).".local/state/dotfiles/codex-base-skills.tsv".text != "");
    }
    {
      name = "claude・agy・codex の 3 エージェント同時有効で衝突なく評価でき、それぞれ独立出力される";
      ok =
        hasFile allThree ".claude/CLAUDE.md"
        && hasFile allThree ".gemini/AGENTS.md"
        && hasFile allThree ".codex/AGENTS.md"
        && hasFile allThree ".claude/skills/pjp-secrets/SKILL.md"
        && hasFile allThree ".gemini/config/skills/pjp-secrets/SKILL.md"
        && hasFile allThree ".codex/skills/pjp-secrets/SKILL.md"
        && hasFile allThree ".local/state/dotfiles/iac-guard.json";
    }
  ];

  # render した中身 (build の結果) の確かめ。script が 0 で終われば通る
  built = [
    {
      name = "codex 単独の AGENTS.md は 32,768 bytes 以下で、YAML frontmatter が無く、共通節があり、条件ブロックを展開してある";
      script = ''
        f=${agentsMd codexOnly}
        [ "$(wc -c <"$f")" -le 32768 ] && [ "$(head -c 3 "$f")" != "---" ] && grep -qF '## ' "$f" && ! grep -qF '<!-- @agent:' "$f"
      '';
    }
    {
      name = "devTracker = false かつ ccPages = false の AGENTS.md にタスク管理節が入らない";
      script = "! grep -qF '## タスク管理' ${agentsMd codexOnly}";
    }
    {
      name = "devTracker = false かつ ccPages = true の AGENTS.md は 32,768 bytes 以下で、cc-pages-tracker 節が入る";
      script = ''
        f=${agentsMd codexCcPagesTracker}
        [ "$(wc -c <"$f")" -le 32768 ] && grep -qF pjp-cc-pages-tracker "$f" && ! grep -qF pjp-dev-tracker "$f"
      '';
    }
    {
      name = "devTracker.enable = true の AGENTS.md は 32,768 bytes 以下で、dev-tracker 節が入る";
      script = ''
        f=${agentsMd codexDevTracker}
        [ "$(wc -c <"$f")" -le 32768 ] && grep -qF pjp-dev-tracker "$f" && ! grep -qF pjp-cc-pages-tracker "$f"
      '';
    }
  ]
  ++ [
    {
      name = "pjp-dotfiles-apply-all の agents/openai.yaml は暗黙に呼ばない policy (allow_implicit_invocation: false)";
      script = ''
        grep -qxF '  allow_implicit_invocation: false' ${
          (files codexOnly).".codex/skills/pjp-dotfiles-apply-all/agents/openai.yaml".source
        }
      '';
    }
  ]
  ++ lib.optional isLinux {
    name = "土台 skill (pjp-hc-hub) の SKILL.md は @SKILL_DIR@ を展開してある";
    script = "! grep -qF @SKILL_DIR@ ${(files codexHub).".codex/skills/pjp-hc-hub/SKILL.md".source}";
  };

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "codex-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "codex-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  ${lib.concatMapStrings (c: ''
    if { ${c.script}
    }; then
      echo ${lib.escapeShellArg "ok   ${c.name}"}
    else
      echo ${lib.escapeShellArg "FAIL ${c.name}"} >&2
      exit 1
    fi
  '') built}
  touch $out
''
